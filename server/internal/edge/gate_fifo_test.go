package edge

import (
	"context"
	"errors"
	"sync"
	"testing"
	"time"
)

// waitForQueued blocks until the gate shows exactly n waiting tickets, so a
// test can fix the arrival order of goroutines instead of hoping for it.
func waitForQueued(t *testing.T, g *gate, n int64) {
	t.Helper()
	deadline := time.Now().Add(3 * time.Second)
	for g.snapshot().Queued != n {
		if time.Now().After(deadline) {
			t.Fatalf("queued never reached %d: %+v", n, g.snapshot())
		}
		time.Sleep(time.Millisecond)
	}
}

func TestGateServesWaitersInStrictArrivalOrder(t *testing.T) {
	const waiters = 12
	g := newGate(1, waiters, 30*time.Second)
	holder, err := g.acquire(context.Background())
	if err != nil {
		t.Fatal(err)
	}

	var (
		mu    sync.Mutex
		order []int
		wg    sync.WaitGroup
	)
	for i := 0; i < waiters; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			release, acquireErr := g.acquire(context.Background())
			if acquireErr != nil {
				t.Errorf("waiter %d: %v", i, acquireErr)
				return
			}
			mu.Lock()
			order = append(order, i)
			mu.Unlock()
			release()
		}()
		// Fix this goroutine's place in line before the next one starts.
		waitForQueued(t, g, int64(i+1))
	}
	holder()
	wg.Wait()

	if len(order) != waiters {
		t.Fatalf("served %d of %d waiters: %v", len(order), waiters, order)
	}
	for position, got := range order {
		if got != position {
			t.Fatalf("service order = %v, want strict arrival order", order)
		}
	}
	if snapshot := g.snapshot(); snapshot.Active != 0 || snapshot.Queued != 0 {
		t.Fatalf("gate did not return to idle: %+v", snapshot)
	}
}

// A request arriving while the slot is momentarily free but others are queued
// must go behind them. The handoff keeps the slot occupied between holders, so
// this is exercised by acquiring in the window after a release.
func TestGateNewArrivalDoesNotBargePastWaiters(t *testing.T) {
	g := newGate(1, 4, 30*time.Second)
	holder, _ := g.acquire(context.Background())

	first := make(chan struct{})
	go func() {
		release, err := g.acquire(context.Background())
		if err == nil {
			close(first)
			time.Sleep(20 * time.Millisecond)
			release()
		}
	}()
	waitForQueued(t, g, 1)

	late := make(chan struct{})
	go func() {
		release, err := g.acquire(context.Background())
		if err == nil {
			select {
			case <-first:
			default:
				t.Error("a later arrival was served before the earlier waiter")
			}
			close(late)
			release()
		}
	}()
	waitForQueued(t, g, 2)

	holder()
	select {
	case <-late:
	case <-time.After(3 * time.Second):
		t.Fatal("late arrival was never served")
	}
}

func TestGateAppliesEachClientsOwnWait(t *testing.T) {
	g := newGate(1, 4, 40*time.Millisecond)
	g.waits = clientWaits{interactive: 40 * time.Millisecond, agent: 5 * time.Second, overrides: map[string]time.Duration{"opencode": 5 * time.Second}}
	holder, _ := g.acquire(context.Background())

	interactive := make(chan error, 1)
	go func() {
		_, err := g.acquireFor(context.Background(), gateRequest{Client: clientClaudeLocal})
		interactive <- err
	}()
	agent := make(chan error, 1)
	go func() {
		release, err := g.acquireFor(context.Background(), gateRequest{Client: clientEigent})
		if err == nil {
			release()
		}
		agent <- err
	}()
	override := make(chan error, 1)
	go func() {
		release, err := g.acquireFor(context.Background(), gateRequest{Client: clientOpenCode})
		if err == nil {
			release()
		}
		override <- err
	}()

	select {
	case err := <-interactive:
		if !errors.Is(err, errQueueTimeout) {
			t.Fatalf("interactive client error = %v, want queue timeout", err)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("interactive client did not time out at its own, short, limit")
	}
	// The agent client has outlived the interactive limit and is still waiting.
	time.Sleep(80 * time.Millisecond)
	for name, ch := range map[string]chan error{"agent": agent, "override": override} {
		select {
		case err := <-ch:
			t.Fatalf("%s client gave up at the interactive limit: %v", name, err)
		default:
		}
	}
	if queued := g.snapshot().Queued; queued != 2 {
		t.Fatalf("queued = %d, want the two long-wait clients", queued)
	}
	holder()
	for name, ch := range map[string]chan error{"agent": agent, "override": override} {
		select {
		case err := <-ch:
			if err != nil {
				t.Fatalf("%s client was not served once the slot freed: %v", name, err)
			}
		case <-time.After(3 * time.Second):
			t.Fatalf("%s client was never served", name)
		}
	}
}

// A ticket that times out leaves the line without reordering anyone behind it.
// The front ticket's wait is long enough for the two behind it to queue first,
// even on a slow runner; a few milliseconds were not.
func TestGateTimedOutTicketLeavesTheOrderIntact(t *testing.T) {
	g := newGate(1, 4, 30*time.Second)
	g.waits = clientWaits{interactive: 30 * time.Second, overrides: map[string]time.Duration{"impatient": time.Second}}
	holder, _ := g.acquire(context.Background())

	results := make(chan string, 3)
	start := func(client string) {
		go func() {
			release, err := g.acquireFor(context.Background(), gateRequest{Client: client})
			if err != nil {
				results <- client + ":" + err.Error()
				return
			}
			results <- client
			release()
		}()
	}
	start("impatient")
	waitForQueued(t, g, 1)
	start("second")
	waitForQueued(t, g, 2)
	start("third")
	waitForQueued(t, g, 3)

	if got := <-results; got != "impatient:"+errQueueTimeout.Error() {
		t.Fatalf("front ticket result = %q, want its timeout", got)
	}
	holder()
	if got := <-results; got != "second" {
		t.Fatalf("after the front ticket left, next served = %q, want second", got)
	}
	if got := <-results; got != "third" {
		t.Fatalf("then served = %q, want third", got)
	}
}

// A waiter cancelled in the same instant a release hands it the slot must not
// strand the slot: it goes straight on to the next ticket.
func TestGateCanceledWaiterReturnsItsSlotToTheNextTicket(t *testing.T) {
	g := newGate(1, 4, 30*time.Second)
	holder, _ := g.acquire(context.Background())

	ctx, cancel := context.WithCancel(context.Background())
	canceled := make(chan error, 1)
	go func() {
		_, err := g.acquire(ctx)
		canceled <- err
	}()
	waitForQueued(t, g, 1)
	served := make(chan struct{})
	go func() {
		release, err := g.acquire(context.Background())
		if err == nil {
			close(served)
			release()
		}
	}()
	waitForQueued(t, g, 2)

	cancel()
	if err := <-canceled; !errors.Is(err, context.Canceled) {
		t.Fatalf("canceled waiter error = %v", err)
	}
	holder()
	select {
	case <-served:
	case <-time.After(3 * time.Second):
		t.Fatal("the slot was stranded after a waiter was canceled")
	}
}

func gateWithServiceTimes(t *testing.T, clock *fakeClock, maxQueue int, hold ...time.Duration) *gate {
	t.Helper()
	g := newGate(1, maxQueue, 30*time.Second)
	g.now = clock.Now
	for _, d := range hold {
		release, err := g.acquire(context.Background())
		if err != nil {
			t.Fatal(err)
		}
		clock.Advance(d)
		release()
	}
	return g
}

func TestGateRetryAfterIsQueuePositionTimesMeanServiceTime(t *testing.T) {
	clock := newFakeClock()
	// Mean of 10 s and 20 s is 15 s.
	g := gateWithServiceTimes(t, clock, 2, 10*time.Second, 20*time.Second)
	if mean := g.snapshot().MeanServiceMS; mean != 15_000 {
		t.Fatalf("mean service = %d ms, want 15000", mean)
	}
	holder, _ := g.acquire(context.Background())
	defer holder()
	for i := 0; i < 2; i++ {
		go func() { _, _ = g.acquire(context.Background()) }()
		waitForQueued(t, g, int64(i+1))
	}

	// Full queue of two: a new request would be third in line behind the
	// running one, so 3 x 15 s.
	_, err := g.acquire(context.Background())
	if !errors.Is(err, errQueueFull) {
		t.Fatalf("error = %v, want queue full", err)
	}
	if got := retryAfterOf(err); got != 45*time.Second {
		t.Fatalf("queue-full Retry-After = %v, want 45s", got)
	}
}

func TestGateRetryAfterOnTimeoutUsesThePositionItHeld(t *testing.T) {
	clock := newFakeClock()
	g := gateWithServiceTimes(t, clock, 4, 30*time.Second)
	g.waits = clientWaits{interactive: 30 * time.Second, overrides: map[string]time.Duration{"patient": 30 * time.Second, "impatient": 30 * time.Millisecond}}
	holder, _ := g.acquire(context.Background())
	defer holder()

	go func() { _, _ = g.acquireFor(context.Background(), gateRequest{Client: "patient"}) }()
	waitForQueued(t, g, 1)
	_, err := g.acquireFor(context.Background(), gateRequest{Client: "impatient"})
	if !errors.Is(err, errQueueTimeout) {
		t.Fatalf("error = %v, want queue timeout", err)
	}
	// One waiter was ahead, so it would have been second: 2 x 30 s.
	if got := retryAfterOf(err); got != 60*time.Second {
		t.Fatalf("timeout Retry-After = %v, want 60s", got)
	}
}

func TestGateRetryAfterIsAssumedWhenNothingHasFinishedAndIsClamped(t *testing.T) {
	g := newGate(1, 1, 30*time.Second)
	holder, _ := g.acquire(context.Background())
	defer holder()
	go func() { _, _ = g.acquire(context.Background()) }()
	waitForQueued(t, g, 1)
	_, err := g.acquire(context.Background())
	if got := retryAfterOf(err); got != 2*assumedServiceTime {
		t.Fatalf("unmeasured Retry-After = %v, want %v", got, 2*assumedServiceTime)
	}

	for _, test := range []struct {
		in, want time.Duration
	}{
		{0, time.Second},
		{200 * time.Millisecond, time.Second},
		{1500 * time.Millisecond, 2 * time.Second},
		{90 * time.Second, 90 * time.Second},
		{10 * time.Hour, maxRetryAfter},
	} {
		if got := clampRetryAfter(test.in); got != test.want {
			t.Errorf("clampRetryAfter(%v) = %v, want %v", test.in, got, test.want)
		}
	}
}

func TestGateServiceTimesKeepOnlyTheRecentSamples(t *testing.T) {
	var s serviceTimes
	for i := 0; i < serviceSamples; i++ {
		s.add(time.Hour)
	}
	for i := 0; i < serviceSamples; i++ {
		s.add(10 * time.Second)
	}
	if got := s.mean(); got != 10*time.Second {
		t.Fatalf("mean = %v, want only the recent samples", got)
	}
	s.add(0)
	s.add(-time.Second)
	if got := s.mean(); got != 10*time.Second {
		t.Fatalf("non-positive samples changed the mean to %v", got)
	}
}

func TestGateSnapshotNamesTheActiveRequestAndTheOldestWait(t *testing.T) {
	clock := newFakeClock()
	g := gateWithServiceTimes(t, clock, 4)
	if snapshot := g.snapshot(); snapshot.ActiveClient != "" || snapshot.ActiveModel != "" || snapshot.OldestWaitMS != 0 || snapshot.Queued != 0 {
		t.Fatalf("idle gate reports %+v", snapshot)
	}

	holder, _ := g.acquireFor(context.Background(), gateRequest{Client: clientEigent, Model: "qwen38-27b-agent-128k"})
	defer holder()
	clock.Advance(3 * time.Second)
	go func() { _, _ = g.acquireFor(context.Background(), gateRequest{Client: clientClaudeLocal, Model: "m2"}) }()
	waitForQueued(t, g, 1)
	clock.Advance(2 * time.Second)
	go func() { _, _ = g.acquireFor(context.Background(), gateRequest{Client: clientOpenCode, Model: "m3"}) }()
	waitForQueued(t, g, 2)
	clock.Advance(time.Second)

	snapshot := g.snapshot()
	if snapshot.ActiveClient != clientEigent || snapshot.ActiveModel != "qwen38-27b-agent-128k" || snapshot.Active != 1 {
		t.Fatalf("active request not reported: %+v", snapshot)
	}
	if snapshot.ActiveForMS != 6_000 {
		t.Fatalf("active for %d ms, want 6000", snapshot.ActiveForMS)
	}
	if snapshot.Queued != 2 || snapshot.OldestWaitMS != 3_000 {
		t.Fatalf("queue = %d waiting, oldest %d ms, want 2 and 3000 (the front ticket, not the newest)", snapshot.Queued, snapshot.OldestWaitMS)
	}
}

func TestGateReleaseIsIdempotent(t *testing.T) {
	g := newGate(1, 1, time.Second)
	release, _ := g.acquire(context.Background())
	release()
	release()
	next, err := g.acquire(context.Background())
	if err != nil {
		t.Fatalf("a second release corrupted the gate: %v", err)
	}
	next()
	if snapshot := g.snapshot(); snapshot.Active != 0 {
		t.Fatalf("active = %d after releases", snapshot.Active)
	}
}
