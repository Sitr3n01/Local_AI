package edge

import (
	"container/list"
	"context"
	"errors"
	"sync"
	"sync/atomic"
	"time"
)

var (
	errQueueFull    = errors.New("inference queue is full")
	errQueueTimeout = errors.New("timed out waiting for inference capacity")
	errControlBusy  = errors.New("model control operation is in progress")
	errDraining     = errors.New("provider is draining for maintenance")
)

// Maintenance lifecycle. A drain refuses *new* admissions only: an admitted
// request keeps its slot and an already queued request keeps waiting for one,
// so the queue drains instead of being discarded.
const (
	maintenanceRunning     = "running"
	maintenanceDraining    = "draining"
	maintenanceDrained     = "maintenance"
	maintenanceRetryAfterS = "30"
)

const (
	// assumedServiceTime is what a refusal assumes one request costs until the
	// gate has seen real ones. It is deliberately modest: an unmeasured guess
	// should not tell a client to go away for minutes.
	assumedServiceTime = 20 * time.Second
	serviceSamples     = 8
	minRetryAfter      = time.Second
	maxRetryAfter      = 300 * time.Second
)

// gate admits inference. It is a ticketed FIFO queue: a request that cannot
// run at once takes a ticket at the back, and a released slot is handed to the
// ticket at the front, never to whichever goroutine happens to be scheduled
// first. Arrival order is therefore the service order, and a ticket that gives
// up (timeout, client gone) leaves without disturbing those behind it.
//
// holders, waiting and service are guarded by control. The atomics mirror the
// counts so observers that already read them lock-free keep doing so.
type gate struct {
	maxActive int
	maxQueue  int64
	// waits resolves how long each client may wait; a request naming no client
	// gets the interactive limit.
	waits    clientWaits
	active   atomic.Int64
	queued   atomic.Int64
	rejected atomic.Uint64
	timedOut atomic.Uint64
	// drainRejected counts admissions refused because the operator drained the
	// provider. It is deliberately separate from rejected/timedOut: a drain
	// refusal is a planned maintenance event, not queue pressure.
	drainRejected atomic.Uint64
	// queueWait records only admissions that actually waited for a slot.
	queueWait *histogram
	control   sync.Mutex
	// controlActive marks an in-progress model load/unload/switch. It excludes
	// inference for the duration of that one operation and is unrelated to the
	// operator-driven maintenance drain below.
	controlActive bool
	draining      bool
	drainSince    time.Time

	holders []*gateTicket
	// reloading is the model load, tier switch or tier growth an admitted request
	// is performing inside its slot, nil otherwise. Guarded by control.
	reloading *gateReloadingState
	waiting   *list.List
	service   serviceTimes
	now       func() time.Time
}

// gateRequest says who is asking. Both fields are produced by the edge itself:
// a label from the small client alphabet and a manifest model ID. Neither can
// carry a credential or free text.
type gateRequest struct {
	Client string
	Model  string
}

type gateTicket struct {
	request  gateRequest
	wait     time.Duration
	enqueued time.Time
	started  time.Time
	ready    chan struct{}
	granted  bool
	element  *list.Element
}

// gateError carries the Retry-After a refusal should advertise next to the
// sentinel that says why. errors.Is still matches the sentinel.
type gateError struct {
	err        error
	retryAfter time.Duration
}

func (e *gateError) Error() string { return e.err.Error() }
func (e *gateError) Unwrap() error { return e.err }

// retryAfterOf returns the advertised delay of a queue refusal, or zero.
func retryAfterOf(err error) time.Duration {
	var refusal *gateError
	if errors.As(err, &refusal) {
		return refusal.retryAfter
	}
	return 0
}

// serviceTimes is a small ring of how long recent admitted requests held the
// slot, which is what a queued request actually waits behind.
type serviceTimes struct {
	samples [serviceSamples]time.Duration
	count   int
	next    int
}

func (s *serviceTimes) add(d time.Duration) {
	if d <= 0 {
		return
	}
	s.samples[s.next] = d
	s.next = (s.next + 1) % serviceSamples
	if s.count < serviceSamples {
		s.count++
	}
}

func (s *serviceTimes) mean() time.Duration {
	if s.count == 0 {
		return 0
	}
	var total time.Duration
	for i := 0; i < s.count; i++ {
		total += s.samples[i]
	}
	return total / time.Duration(s.count)
}

func newGate(maxActive, maxQueue int, wait time.Duration) *gate {
	return &gate{
		maxActive: maxActive,
		maxQueue:  int64(maxQueue),
		waits:     clientWaits{interactive: wait},
		queueWait: newHistogram(0.05, 0.1, 0.5, 1, 5, 15, 30, 60, 120, 300),
		waiting:   list.New(),
		now:       time.Now,
	}
}

// acquire admits a request that names no client; it waits the default time.
func (g *gate) acquire(ctx context.Context) (func(), error) {
	return g.acquireFor(ctx, gateRequest{})
}

func (g *gate) acquireFor(ctx context.Context, request gateRequest) (func(), error) {
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	g.control.Lock()
	if err := g.admissionError(); err != nil {
		g.control.Unlock()
		return nil, err
	}
	// A free slot is taken only when nobody is queued. Barging past a waiter
	// would break arrival order; a non-empty queue normally implies a busy slot,
	// but the check keeps the invariant independent of that.
	if len(g.holders) < g.maxActive && g.waiting.Len() == 0 {
		ticket := g.newTicket(request)
		g.grantLocked(ticket)
		g.control.Unlock()
		return g.releaser(ticket), nil
	}
	if int64(g.waiting.Len()) >= g.maxQueue {
		g.rejected.Add(1)
		retry := g.retryAfterLocked(g.waiting.Len() + 1)
		g.control.Unlock()
		return nil, &gateError{err: errQueueFull, retryAfter: retry}
	}
	ticket := g.newTicket(request)
	ticket.element = g.waiting.PushBack(ticket)
	g.queued.Add(1)
	g.control.Unlock()

	timer := time.NewTimer(ticket.wait)
	defer timer.Stop()
	select {
	case <-ticket.ready:
		g.queueWait.observe(g.now().Sub(ticket.enqueued))
		return g.releaser(ticket), nil
	case <-ctx.Done():
		return g.abandon(ticket, ctx.Err())
	case <-timer.C:
		return g.abandon(ticket, errQueueTimeout)
	}
}

func (g *gate) newTicket(request gateRequest) *gateTicket {
	return &gateTicket{
		request:  request,
		wait:     g.waits.forClient(request.Client),
		enqueued: g.now(),
		ready:    make(chan struct{}),
	}
}

// abandon removes a ticket that stopped waiting. If a release granted it in the
// same instant, the ticket is in fact running: a timeout then keeps the slot
// rather than discarding work already admitted, and a cancellation hands it
// straight back so the next ticket is not stranded behind a request that left.
func (g *gate) abandon(ticket *gateTicket, cause error) (func(), error) {
	g.control.Lock()
	if ticket.granted {
		if errors.Is(cause, errQueueTimeout) {
			g.control.Unlock()
			g.queueWait.observe(g.now().Sub(ticket.enqueued))
			return g.releaser(ticket), nil
		}
		g.releaseLocked(ticket)
		g.control.Unlock()
		return nil, cause
	}
	ahead := 0
	for element := g.waiting.Front(); element != nil && element != ticket.element; element = element.Next() {
		ahead++
	}
	g.waiting.Remove(ticket.element)
	g.queued.Add(-1)
	if !errors.Is(cause, errQueueTimeout) {
		g.control.Unlock()
		return nil, cause
	}
	g.timedOut.Add(1)
	retry := g.retryAfterLocked(ahead + 1)
	g.control.Unlock()
	return nil, &gateError{err: cause, retryAfter: retry}
}

// grantLocked makes a ticket a holder and wakes it. control must be held.
func (g *gate) grantLocked(ticket *gateTicket) {
	ticket.granted = true
	ticket.started = g.now()
	g.holders = append(g.holders, ticket)
	g.active.Add(1)
	close(ticket.ready)
}

func (g *gate) releaser(ticket *gateTicket) func() {
	var once sync.Once
	return func() {
		once.Do(func() {
			g.control.Lock()
			g.releaseLocked(ticket)
			g.control.Unlock()
		})
	}
}

// releaseLocked frees a holder's slot and hands it to the ticket at the front
// of the queue. control must be held.
func (g *gate) releaseLocked(ticket *gateTicket) {
	for index, holder := range g.holders {
		if holder == ticket {
			g.holders = append(g.holders[:index], g.holders[index+1:]...)
			g.active.Add(-1)
			g.service.add(g.now().Sub(ticket.started))
			break
		}
	}
	for len(g.holders) < g.maxActive && g.waiting.Len() > 0 {
		next := g.waiting.Remove(g.waiting.Front()).(*gateTicket)
		g.queued.Add(-1)
		g.grantLocked(next)
	}
}

// retryAfterLocked estimates when a request at the given queue position
// (1 = next to run once the current request ends) will be served: the position
// times the recent mean time a request holds the slot. It is an estimate, so it
// is clamped to a range a client can act on. control must be held.
func (g *gate) retryAfterLocked(position int) time.Duration {
	if position < 1 {
		position = 1
	}
	mean := g.service.mean()
	if mean <= 0 {
		mean = assumedServiceTime
	}
	return clampRetryAfter(time.Duration(position) * mean)
}

func clampRetryAfter(d time.Duration) time.Duration {
	// Round up to whole seconds: Retry-After is an integer, and rounding down
	// would invite a retry that is certain to be early.
	d = (d + time.Second - 1) / time.Second * time.Second
	if d < minRetryAfter {
		return minRetryAfter
	}
	if d > maxRetryAfter {
		return maxRetryAfter
	}
	return d
}

// admissionError requires control to be locked by the caller.
func (g *gate) admissionError() error {
	if g.draining {
		g.drainRejected.Add(1)
		return errDraining
	}
	if g.controlActive {
		return errControlBusy
	}
	return nil
}

// busy reports whether inference is running or queued. It is a point-in-time
// reading used only to decide whether a health probe needs the slot at all.
func (g *gate) busy() bool {
	g.control.Lock()
	defer g.control.Unlock()
	return len(g.holders) > 0 || g.waiting.Len() > 0
}

func (g *gate) beginControl() (func(), bool) {
	g.control.Lock()
	defer g.control.Unlock()
	if g.controlActive || g.active.Load() != 0 || g.queued.Load() != 0 {
		return nil, false
	}
	g.controlActive = true
	return func() {
		g.control.Lock()
		g.controlActive = false
		g.control.Unlock()
	}, true
}

// drain stops admitting new inference. It never cancels an admitted request and
// never discards a queued one; both are allowed to finish. Calling it while
// already draining preserves the original start time so the reported duration
// stays honest.
func (g *gate) drain(now time.Time) maintenanceSnapshot {
	g.control.Lock()
	if !g.draining {
		g.draining = true
		g.drainSince = now.UTC()
	}
	g.control.Unlock()
	return g.maintenance(now)
}

// resume returns the gate to RUNNING. Maintenance is process-local state: a
// restarted edge always comes back running, which keeps the edge stateless and
// makes a crash during maintenance recoverable without an operator.
func (g *gate) resume() maintenanceSnapshot {
	g.control.Lock()
	g.draining = false
	g.drainSince = time.Time{}
	g.control.Unlock()
	return g.maintenance(time.Now())
}

func (g *gate) maintenance(now time.Time) maintenanceSnapshot {
	g.control.Lock()
	draining := g.draining
	since := g.drainSince
	g.control.Unlock()

	active := g.active.Load()
	queued := g.queued.Load()
	snapshot := maintenanceSnapshot{
		State:    maintenanceRunning,
		Draining: draining,
		Active:   active,
		Queued:   queued,
		Rejected: g.drainRejected.Load(),
	}
	if !draining {
		return snapshot
	}
	snapshot.Drained = active == 0 && queued == 0
	snapshot.State = maintenanceDraining
	if snapshot.Drained {
		snapshot.State = maintenanceDrained
	}
	if !since.IsZero() {
		snapshot.Since = since.Format(time.RFC3339)
		seconds := int64(now.UTC().Sub(since) / time.Second)
		if seconds < 0 {
			seconds = 0
		}
		snapshot.Seconds = &seconds
	}
	return snapshot
}

func (g *gate) snapshot() gateSnapshot {
	g.control.Lock()
	defer g.control.Unlock()
	now := g.now()
	snapshot := gateSnapshot{
		Active:           g.active.Load(),
		Queued:           g.queued.Load(),
		MaxActive:        g.maxActive,
		MaxQueue:         int(g.maxQueue),
		WaitSeconds:      int(g.waits.interactive / time.Second),
		AgentWaitSeconds: int(g.waits.agent / time.Second),
		Rejected:         g.rejected.Load(),
		TimedOut:         g.timedOut.Load(),
		MeanServiceMS:    g.service.mean().Milliseconds(),
		Reloading:        g.reloadingLocked(now),
	}
	if len(g.holders) > 0 {
		// With one active request this is that request. Were more allowed, the
		// longest-running holder is the one a waiting client is behind.
		oldest := g.holders[0]
		snapshot.ActiveClient = oldest.request.Client
		snapshot.ActiveModel = oldest.request.Model
		snapshot.ActiveForMS = now.Sub(oldest.started).Milliseconds()
	}
	if front := g.waiting.Front(); front != nil {
		snapshot.OldestWaitMS = now.Sub(front.Value.(*gateTicket).enqueued).Milliseconds()
	}
	return snapshot
}

// gateSnapshot is the queue as an observer sees it. Queued is the number
// waiting. The fields after TimedOut are additive and say, for a second
// application, whether the server is busy for someone else and for how long;
// none of them can carry a credential, a prompt, or a header.
type gateSnapshot struct {
	Active           int64  `json:"active"`
	Queued           int64  `json:"queued"`
	MaxActive        int    `json:"max_active"`
	MaxQueue         int    `json:"max_queue"`
	WaitSeconds      int    `json:"wait_timeout_seconds"`
	AgentWaitSeconds int    `json:"agent_wait_timeout_seconds"`
	Rejected         uint64 `json:"rejected_total"`
	TimedOut         uint64 `json:"timed_out_total"`
	// ActiveClient and ActiveModel name the request holding the slot and are
	// omitted while the gate is idle. ActiveForMS is how long it has held it.
	ActiveClient string `json:"active_client,omitempty"`
	ActiveModel  string `json:"active_model,omitempty"`
	ActiveForMS  int64  `json:"active_for_ms"`
	// OldestWaitMS is how long the request at the front of the queue has been
	// waiting; zero when nobody waits.
	OldestWaitMS int64 `json:"oldest_wait_ms"`
	// MeanServiceMS is the mean slot hold time of recent requests, the figure
	// Retry-After is computed from; zero until a request has finished.
	MeanServiceMS int64 `json:"mean_service_ms"`
	// Reloading is the model load, switch or tier growth the slot holder is
	// waiting for, or null. The app shows it as "widening the context".
	Reloading *reloadingSnapshot `json:"reloading"`
}

// maintenanceSnapshot is the operator-facing view of the drain lifecycle. It
// carries counts and timing only; nothing here identifies a request.
type maintenanceSnapshot struct {
	State    string `json:"state"`
	Draining bool   `json:"draining"`
	Drained  bool   `json:"drained"`
	Active   int64  `json:"active"`
	Queued   int64  `json:"queued"`
	Since    string `json:"since,omitempty"`
	Seconds  *int64 `json:"draining_seconds,omitempty"`
	Rejected uint64 `json:"rejected_total"`
}

func maintenanceLevel(state string) int {
	switch state {
	case maintenanceDraining:
		return 1
	case maintenanceDrained:
		return 2
	default:
		return 0
	}
}

// gateReloadingState is a model load, a model switch or a tier growth that the
// request holding the slot is waiting for. Model and tier come from the
// manifest and the reason from a fixed list, so none can carry a credential, a
// prompt or a header.
type gateReloadingState struct {
	Model  string
	Tier   string
	Reason string
	Since  time.Time
}

// reloadingSnapshot is the observer's view of gateReloadingState. since_ms is
// how long the reload has been going on.
type reloadingSnapshot struct {
	Model   string `json:"model"`
	Tier    string `json:"tier"`
	Reason  string `json:"reason"`
	SinceMS int64  `json:"since_ms"`
}

// beginReload marks the slot holder as reloading and returns the function that
// ends it. The slot is not released in between: a reload is part of the request
// that caused it, which is what keeps arrival order intact while a model loads.
func (g *gate) beginReload(model, tier, reason string) func() {
	state := &gateReloadingState{Model: model, Tier: tier, Reason: reason, Since: g.now()}
	g.control.Lock()
	g.reloading = state
	g.control.Unlock()
	var once sync.Once
	return func() {
		once.Do(func() {
			g.control.Lock()
			if g.reloading == state {
				g.reloading = nil
			}
			g.control.Unlock()
		})
	}
}

// reloadingLocked reads the reload in progress. control must be held.
func (g *gate) reloadingLocked(now time.Time) *reloadingSnapshot {
	if g.reloading == nil {
		return nil
	}
	return &reloadingSnapshot{
		Model: g.reloading.Model, Tier: g.reloading.Tier, Reason: g.reloading.Reason,
		SinceMS: now.Sub(g.reloading.Since).Milliseconds(),
	}
}
