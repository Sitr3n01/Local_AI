package monitor

import (
	"context"
	"encoding/json"
	"errors"
	"net/url"
	"runtime"
	"sync"
	"sync/atomic"
	"time"

	"github.com/sitr3n/local-ai-provider/internal/adminpipe"
)

const (
	// sampleInterval is the page's refresh rate and the history's resolution.
	sampleInterval = time.Second
	// historyLength is two minutes of samples: enough to see a request start,
	// run and finish on one sparkline.
	historyLength = 120
	// statusInterval is slower than the sample: the status makes the edge ask
	// the router what is running, and none of it moves second to second.
	statusInterval   = 2 * time.Second
	inferenceTimeout = 800 * time.Millisecond
	statusTimeout    = 1800 * time.Millisecond
)

// Activity phases, in the order the page reasons about them.
const (
	phaseOffline    = "offline"    // the edge did not answer
	phaseDraining   = "draining"   // maintenance: new requests are refused
	phaseLoading    = "loading"    // the router is starting a model process
	phasePrompt     = "prompt"     // a streamed request before its first token
	phaseWorking    = "working"    // a request the edge cannot see into
	phaseGenerating = "generating" // tokens are arriving
	phaseQueued     = "queued"     // requests wait for the admission slot
	phaseReady      = "ready"      // a model is loaded and nothing runs
	phaseIdle       = "idle"       // nothing is loaded
)

// Options is what a collector needs to know about its deployment. The URLs are
// validated by the caller; ControlURL is the only one the monitor contacts over
// HTTP, and Control.Pipe the only administrative channel it may use.
type Options struct {
	Version     string
	Environment string
	ControlURL  *url.URL
	DataURL     *url.URL
	Control     ControlOptions
	// Log receives metadata-only events: an operation's ID, verb, model and
	// state. Nil discards them.
	Log func(event string, fields map[string]any)
}

type snapshot struct {
	GeneratedAt string         `json:"generated_at"`
	Monitor     monitorInfo    `json:"monitor"`
	Activity    activity       `json:"activity"`
	Control     controlView    `json:"control"`
	Edge        edgeView       `json:"edge"`
	Hardware    hardwareSample `json:"hardware"`
	Machine     machineInfo    `json:"machine"`
	History     historyView    `json:"history"`
}

type monitorInfo struct {
	Version     string `json:"version"`
	Environment string `json:"environment"`
	StartedAt   string `json:"started_at"`
	IntervalMS  int64  `json:"interval_ms"`
	DataURL     string `json:"data_url"`
	ControlURL  string `json:"control_url"`
}

// edgeView carries the last status even when it is old, with its age: the
// roster and the release identity are still worth showing while the edge
// restarts, as long as the page can say they are stale.
type edgeView struct {
	Reachable   bool           `json:"reachable"`
	Telemetry   string         `json:"telemetry"`
	StatusAgeMS *int64         `json:"status_age_ms"`
	Status      *edgeStatus    `json:"status"`
	Inference   *edgeInference `json:"inference"`
}

type activity struct {
	Phase  string    `json:"phase"`
	Model  string    `json:"model,omitempty"`
	Queued int64     `json:"queued"`
	Live   *edgeLive `json:"live,omitempty"`
}

type historyView struct {
	TokensPerSecond    []*float64 `json:"tokens_per_second"`
	GPUUtil            []*float64 `json:"gpu_util"`
	VRAMDedicatedMiB   []*float64 `json:"vram_dedicated_mib"`
	VRAMSharedMiB      []*float64 `json:"vram_shared_mib"`
	CPUUtil            []*float64 `json:"cpu_util"`
	RAMUsedBytes       []*float64 `json:"ram_used_bytes"`
	CommitUsedBytes    []*float64 `json:"commit_used_bytes"`
	DiskBytesPerSecond []*float64 `json:"disk_bytes_per_second"`
}

// series is a fixed ring. It never grows, so a monitor left open for a month
// holds the same two minutes it held after two minutes.
type series struct {
	values [historyLength]*float64
	next   int
	filled int
}

func (s *series) push(value *float64) {
	s.values[s.next] = value
	s.next = (s.next + 1) % historyLength
	if s.filled < historyLength {
		s.filled++
	}
}

// ordered returns the samples oldest first.
func (s *series) ordered() []*float64 {
	out := make([]*float64, 0, s.filled)
	start := (s.next - s.filled + historyLength) % historyLength
	for index := 0; index < s.filled; index++ {
		out = append(out, s.values[(start+index)%historyLength])
	}
	return out
}

// Collector samples once a second and keeps the encoded result, so every open
// page is served the same bytes and a second viewer costs nothing.
type Collector struct {
	options  Options
	edge     *edgeClient
	hardware hardwareSampler
	now      func() time.Time
	started  time.Time
	machine  machineInfo

	statusMu sync.Mutex
	status   *edgeStatus
	statusAt time.Time

	// Owned by the sampling goroutine.
	history struct {
		tokens, gpu, vram, shared, cpu, ram, commit, disk series
	}

	control *controller
	encoded atomic.Pointer[[]byte]
}

// NewCollector prepares a collector; Run starts it.
func NewCollector(options Options) *Collector {
	collector := newCollector(options, newHardwareSampler(), time.Now)
	collector.control = newController(options, collector)
	return collector
}

func newCollector(options Options, hardware hardwareSampler, now func() time.Time) *Collector {
	return &Collector{
		options:  options,
		edge:     newEdgeClient(options.ControlURL),
		hardware: hardware,
		now:      now,
		started:  now(),
		machine:  hardware.info(),
	}
}

// newController binds the controls to this collector's view of the edge: the
// roster a request is checked against is the status the page is showing.
func newController(options Options, collector *Collector) *controller {
	log := options.Log
	if log == nil {
		log = func(string, map[string]any) {}
	}
	control := &controller{
		environment: options.Environment,
		approver:    newApprover(),
		status: func() *edgeStatus {
			status, _ := collector.lastStatus()
			return status
		},
		refresh: func() { collector.refreshStatus(context.Background()) },
		now:     collector.now,
		log:     log,
	}
	switch {
	case options.Control.Pipe == "":
		control.reason = "disabled"
	case runtime.GOOS != "windows":
		control.reason = "unsupported"
	default:
		client, err := adminpipe.NewClient(adminpipe.DialOptions{
			Name:               options.Control.Pipe,
			Timeout:            operationTimeout,
			ExpectedServerPath: options.Control.Server,
		})
		if err != nil {
			control.reason = "misconfigured"
		} else {
			control.executor = client
		}
	}
	return control
}

// Run samples until ctx ends. The first sample is taken at once, so a page
// opened immediately after start is not left empty for a second.
func (c *Collector) Run(ctx context.Context) {
	defer c.hardware.close()
	go c.pollStatus(ctx)
	c.refreshStatus(ctx)
	c.tick(ctx)
	ticker := time.NewTicker(sampleInterval)
	defer ticker.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
			c.tick(ctx)
		}
	}
}

// Snapshot returns the latest encoded snapshot, or nil before the first one.
func (c *Collector) Snapshot() []byte {
	if encoded := c.encoded.Load(); encoded != nil {
		return *encoded
	}
	return nil
}

func (c *Collector) pollStatus(ctx context.Context) {
	ticker := time.NewTicker(statusInterval)
	defer ticker.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
			c.refreshStatus(ctx)
		}
	}
}

func (c *Collector) refreshStatus(ctx context.Context) {
	requestCtx, cancel := context.WithTimeout(ctx, statusTimeout)
	defer cancel()
	status, err := c.edge.status(requestCtx)
	c.statusMu.Lock()
	defer c.statusMu.Unlock()
	if err == nil {
		c.status = status
		c.statusAt = c.now()
	}
}

func (c *Collector) lastStatus() (*edgeStatus, time.Time) {
	c.statusMu.Lock()
	defer c.statusMu.Unlock()
	return c.status, c.statusAt
}

// tick takes one sample: the edge's live numbers and the machine's, side by
// side, so the page never pairs a GPU reading with a request from another
// second.
func (c *Collector) tick(ctx context.Context) {
	status, statusAt := c.lastStatus()

	var inference *edgeInference
	var inferenceErr error
	done := make(chan struct{})
	go func() {
		defer close(done)
		requestCtx, cancel := context.WithTimeout(ctx, inferenceTimeout)
		defer cancel()
		inference, inferenceErr = c.edge.inference(requestCtx)
	}()
	preferred := ""
	if status != nil {
		preferred = status.GPUMemory.Adapter
	}
	sample := c.hardware.sample(preferred)
	<-done

	now := c.now()
	view := edgeView{Status: status, Inference: inference}
	switch {
	case inferenceErr == nil:
		view.Reachable, view.Telemetry = true, "ok"
	case errors.Is(inferenceErr, errTelemetryUnavailable):
		// An older edge: reachable, without per-request numbers.
		view.Reachable, view.Telemetry = true, "unavailable"
	default:
		view.Telemetry = "error"
	}
	if status != nil {
		age := now.Sub(statusAt).Milliseconds()
		view.StatusAgeMS = &age
	}

	current := deriveActivity(view.Reachable, status, inference)
	c.record(current, sample)

	encoded, err := json.Marshal(snapshot{
		GeneratedAt: now.UTC().Format(time.RFC3339Nano),
		Monitor: monitorInfo{
			Version:     c.options.Version,
			Environment: c.options.Environment,
			StartedAt:   c.started.UTC().Format(time.RFC3339Nano),
			IntervalMS:  sampleInterval.Milliseconds(),
			DataURL:     urlString(c.options.DataURL),
			ControlURL:  urlString(c.options.ControlURL),
		},
		Activity: current,
		Control:  c.control.view(),
		Edge:     view,
		Hardware: sample,
		Machine:  c.machine,
		History: historyView{
			TokensPerSecond:    c.history.tokens.ordered(),
			GPUUtil:            c.history.gpu.ordered(),
			VRAMDedicatedMiB:   c.history.vram.ordered(),
			VRAMSharedMiB:      c.history.shared.ordered(),
			CPUUtil:            c.history.cpu.ordered(),
			RAMUsedBytes:       c.history.ram.ordered(),
			CommitUsedBytes:    c.history.commit.ordered(),
			DiskBytesPerSecond: c.history.disk.ordered(),
		},
	})
	if err == nil {
		c.encoded.Store(&encoded)
	}
}

func (c *Collector) record(current activity, sample hardwareSample) {
	c.history.tokens.push(generationRate(current))
	c.history.gpu.push(sample.GPUUtil)
	c.history.vram.push(sample.VRAMDedicatedMiB)
	c.history.shared.push(sample.VRAMSharedMiB)
	c.history.cpu.push(sample.CPUUtil)
	c.history.ram.push(sample.RAMUsedBytes)
	c.history.commit.push(sample.CommitUsedBytes)
	var disk *float64
	if sample.DiskReadBPS != nil || sample.DiskWriteBPS != nil {
		total := 0.0
		if sample.DiskReadBPS != nil {
			total += *sample.DiskReadBPS
		}
		if sample.DiskWriteBPS != nil {
			total += *sample.DiskWriteBPS
		}
		disk = &total
	}
	c.history.disk.push(disk)
}

// generationRate is what the speed sparkline plots: the live decode rate while
// tokens arrive, zero while nothing is being generated - which is true, not a
// gap - and nothing at all when the edge could not be asked.
func generationRate(current activity) *float64 {
	switch {
	case current.Phase == phaseOffline:
		return nil
	case current.Phase == phaseGenerating && current.Live != nil:
		return current.Live.TokensPerSecond
	default:
		return ptr(0)
	}
}

// deriveActivity names what the server is doing, from the most specific
// evidence to the least. A request in flight outranks the router's state, and
// the queue is reported beside it rather than hiding it.
func deriveActivity(reachable bool, status *edgeStatus, inference *edgeInference) activity {
	if !reachable {
		return activity{Phase: phaseOffline}
	}
	gate := edgeGate{}
	switch {
	case inference != nil:
		gate = inference.Gate
	case status != nil:
		gate = status.Gate
	}
	current := activity{Queued: gate.Queued}
	if status != nil && status.Maintenance.Draining {
		current.Phase = phaseDraining
		return current
	}
	if inference != nil && len(inference.Live) > 0 {
		live := inference.Live[0]
		current.Live = &live
		current.Model = live.Model
		switch {
		case live.Phase == "generating":
			current.Phase = phaseGenerating
		case processStarting(status, live.Model):
			current.Phase = phaseLoading
		case !live.Stream:
			current.Phase = phaseWorking
		default:
			current.Phase = phasePrompt
		}
		return current
	}
	if model := startingModel(status); model != "" {
		current.Phase, current.Model = phaseLoading, model
		return current
	}
	switch {
	case gate.Active > 0:
		// Only an edge without telemetry gets here: something is admitted and
		// the edge cannot say what.
		current.Phase = phaseWorking
	case gate.Queued > 0:
		current.Phase = phaseQueued
	case status != nil && status.ActiveModel != "":
		current.Phase, current.Model = phaseReady, status.ActiveModel
	default:
		current.Phase = phaseIdle
	}
	return current
}

func processStarting(status *edgeStatus, model string) bool {
	if status == nil {
		return false
	}
	for _, entry := range status.ModelStatuses {
		if entry.ID == model {
			return entry.ProcessState == "starting"
		}
	}
	return false
}

func startingModel(status *edgeStatus) string {
	if status == nil {
		return ""
	}
	for _, entry := range status.ModelStatuses {
		if entry.ProcessState == "starting" {
			return entry.ID
		}
	}
	return ""
}

func urlString(value *url.URL) string {
	if value == nil {
		return ""
	}
	return value.String()
}
