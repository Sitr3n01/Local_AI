package monitor

import (
	"sort"
	"strings"
	"sync"
	"time"
)

// The timeline is what happened, in order, so a result the operator did not
// see when it happened is still there when they look. Every event is a code
// and a handful of typed fields; the page turns the code into a sentence. No
// event carries free text: a model is an ID the edge listed, a source is the
// label discovery gave a tool, and a detail is itself a code.

const (
	timelineLength = 200
	timelineShown  = 50
)

// Event codes. The page keeps one sentence per code.
const (
	eventMonitorStarted  = "monitor_started"
	eventEdgeUp          = "edge_up"
	eventEdgeDown        = "edge_down"
	eventModelLoading    = "model_loading"
	eventModelLoaded     = "model_loaded"
	eventModelUnloaded   = "model_unloaded"
	eventOpRequested     = "op_requested"
	eventOpConfirmed     = "op_confirmed"
	eventOpSucceeded     = "op_succeeded"
	eventOpFailed        = "op_failed"
	eventOpDeclined      = "op_declined"
	eventOpExpired       = "op_expired"
	eventRequestFailed   = "request_failed"
	eventVRAMPressure    = "vram_pressure"
	eventCapacityChanged = "capacity_changed"
	eventExternalStarted = "external_started"
	eventExternalStopped = "external_stopped"
	eventAdvisoryRaised  = "advisory_raised"
	eventAdvisoryCleared = "advisory_cleared"
)

// Severities, from the page's point of view.
const (
	severityInfo    = "info"
	severityOK      = "ok"
	severityWarn    = "warn"
	severityDanger  = "danger"
	severityNeutral = "neutral"
)

type timelineEvent struct {
	At       string `json:"at"`
	Code     string `json:"code"`
	Severity string `json:"severity"`
	// Model is a roster model ID, or the model another tool reported.
	Model string `json:"model,omitempty"`
	// Source names a tool or a process: a discovery label or an image name.
	Source string `json:"source,omitempty"`
	// Detail is a code: an action, a reason, an error, a state.
	Detail string `json:"detail,omitempty"`
	// Value is the event's number: a duration in ms, an HTTP status, a
	// percentage. Its meaning is fixed per code.
	Value *float64 `json:"value,omitempty"`
}

type timeline struct {
	mu     sync.Mutex
	events []timelineEvent // oldest first
}

func (t *timeline) add(event timelineEvent) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.events = append(t.events, event)
	if len(t.events) > timelineLength {
		t.events = append([]timelineEvent(nil), t.events[len(t.events)-timelineLength:]...)
	}
}

// recent returns up to limit events, newest first.
func (t *timeline) recent(limit int) []timelineEvent {
	t.mu.Lock()
	defer t.mu.Unlock()
	out := make([]timelineEvent, 0, limit)
	for index := len(t.events) - 1; index >= 0 && len(out) < limit; index-- {
		out = append(out, t.events[index])
	}
	return out
}

// operationEvent turns an operation's new state into the event that says so.
func operationEvent(view operationView, at time.Time) timelineEvent {
	event := timelineEvent{At: at.UTC().Format(time.RFC3339Nano), Model: view.Model, Detail: view.Action}
	if view.Action == actionStopSource {
		event.Source = view.Target
	}
	switch view.State {
	case stateAwaitingConfirmation:
		event.Code, event.Severity = eventOpRequested, severityNeutral
	case stateRunning:
		event.Code, event.Severity = eventOpConfirmed, severityInfo
	case stateSucceeded:
		event.Code, event.Severity = eventOpSucceeded, severityOK
		if view.DurationMS != nil {
			event.Value = ptr(float64(*view.DurationMS))
		}
	case stateFailed:
		event.Code, event.Severity = eventOpFailed, severityDanger
		event.Detail = view.Action + ":" + view.Error
	case stateDeclined:
		event.Code, event.Severity = eventOpDeclined, severityNeutral
	case stateExpired:
		event.Code, event.Severity = eventOpExpired, severityNeutral
	default:
		event.Code, event.Severity = eventOpRequested, severityNeutral
	}
	return event
}

const (
	// capacitySettle is how long a model's admission verdict must hold before
	// a change is an event: a model a gibibyte from its limit would otherwise
	// flip with every browser tab.
	capacitySettle = 15 * time.Second
	// loadSamples is how many past loads of a model are kept to estimate the
	// next one.
	loadSamples = 5
	// failureMemory bounds the failed requests remembered so one is reported
	// once.
	failureMemory = 256
)

type capacityState struct {
	reported  bool
	available bool
	pending   bool
	since     time.Time
}

// observer compares each sample with the one before and records what changed.
// It is owned by the sampling goroutine.
type observer struct {
	started       bool
	reachable     bool
	active        string
	starting      map[string]time.Time
	startingBy    map[string]string
	gpuState      string
	capacity      map[string]*capacityState
	external      map[string]string
	failures      map[string]time.Time
	loads         map[string][]int64
	sawFirstState bool
}

func newObserver() *observer {
	return &observer{
		starting:   make(map[string]time.Time),
		startingBy: make(map[string]string),
		capacity:   make(map[string]*capacityState),
		external:   make(map[string]string),
		failures:   make(map[string]time.Time),
		loads:      make(map[string][]int64),
	}
}

// observe records the events this sample implies. running is the operation in
// progress, used to tell a load the operator asked for from one a request set
// off.
func (o *observer) observe(now time.Time, reachable bool, status *edgeStatus, inference *edgeInference,
	sources []inferenceSource, running *operationView, add func(timelineEvent)) {
	at := now.UTC().Format(time.RFC3339Nano)

	// The edge's reachability. The first sample only sets the baseline, except
	// that an edge already down at start is worth saying.
	if !o.started {
		o.started = true
		o.reachable = reachable
		if !reachable {
			add(timelineEvent{At: at, Code: eventEdgeDown, Severity: severityDanger})
		}
	} else if reachable != o.reachable {
		o.reachable = reachable
		if reachable {
			event := timelineEvent{At: at, Code: eventEdgeUp, Severity: severityOK}
			if status != nil {
				event.Detail = status.Version
			}
			add(event)
		} else {
			add(timelineEvent{At: at, Code: eventEdgeDown, Severity: severityDanger})
		}
	}

	if status != nil && reachable {
		o.observeModels(now, at, status, running, add)
		o.observeCapacity(now, at, status, add)
		if state := status.GPUMemory.State; state != o.gpuState {
			previous := o.gpuState
			o.gpuState = state
			// "unknown" comes and goes with the loaded model; only a judged
			// change is news, and the first judgement only if it is bad.
			if state != "" && state != "unknown" && (previous != "" && previous != "unknown" || state != "ok") {
				severity := severityOK
				switch state {
				case "elevated":
					severity = severityWarn
				case "pressured":
					severity = severityDanger
				}
				add(timelineEvent{At: at, Code: eventVRAMPressure, Severity: severity, Detail: state, Model: status.ActiveModel})
			}
		}
	}

	if inference != nil {
		o.observeFailures(now, inference, add)
	}
	o.observeExternal(at, sources, add)
}

func (o *observer) observeModels(now time.Time, at string, status *edgeStatus, running *operationView, add func(timelineEvent)) {
	// A model the router is starting.
	starting := map[string]bool{}
	for _, entry := range status.ModelStatuses {
		if entry.ProcessState != "starting" {
			continue
		}
		starting[entry.ID] = true
		if _, seen := o.starting[entry.ID]; seen {
			continue
		}
		o.starting[entry.ID] = now
		by := "request"
		if running != nil && running.Action == actionSwitch && running.Model == entry.ID {
			by = "operation"
		}
		o.startingBy[entry.ID] = by
		add(timelineEvent{At: at, Code: eventModelLoading, Severity: severityInfo, Model: entry.ID, Detail: by})
	}

	// A model that was starting and now is not: ready if it is the active one,
	// otherwise its start failed and the router let it go.
	active := status.ActiveModel
	loadedNow := map[string]bool{}
	for model, since := range o.starting {
		if starting[model] {
			continue
		}
		by := o.startingBy[model]
		delete(o.starting, model)
		delete(o.startingBy, model)
		if active != model {
			continue
		}
		loadedNow[model] = true
		duration := now.Sub(since).Milliseconds()
		o.recordLoad(model, duration)
		add(timelineEvent{At: at, Code: eventModelLoaded, Severity: severityOK, Model: model, Detail: by, Value: ptr(float64(duration))})
	}

	if !o.sawFirstState {
		// The first status describes the machine as found, not a change.
		o.sawFirstState = true
		o.active = active
		return
	}
	if active == o.active {
		return
	}
	if o.active != "" {
		add(timelineEvent{At: at, Code: eventModelUnloaded, Severity: severityNeutral, Model: o.active})
	}
	// The router counts a starting model as running, so a new active model is
	// either still starting (reported when it is ready), just reported ready,
	// or one that loaded between two samples.
	if active != "" && !starting[active] && !loadedNow[active] {
		by := "request"
		if running != nil && running.Action == actionSwitch && running.Model == active {
			by = "operation"
		}
		add(timelineEvent{At: at, Code: eventModelLoaded, Severity: severityOK, Model: active, Detail: by})
	}
	o.active = active
}

func (o *observer) recordLoad(model string, ms int64) {
	if ms <= 0 {
		return
	}
	samples := append(o.loads[model], ms)
	if len(samples) > loadSamples {
		samples = samples[len(samples)-loadSamples:]
	}
	o.loads[model] = samples
}

// loadStat is what past loads of one model say about the next.
type loadStat struct {
	Count    int   `json:"count"`
	MedianMS int64 `json:"median_ms"`
	LastMS   int64 `json:"last_ms"`
}

func (o *observer) loadStats() map[string]loadStat {
	out := make(map[string]loadStat, len(o.loads))
	for model, samples := range o.loads {
		if len(samples) == 0 {
			continue
		}
		sorted := append([]int64(nil), samples...)
		sort.Slice(sorted, func(i, j int) bool { return sorted[i] < sorted[j] })
		out[model] = loadStat{Count: len(samples), MedianMS: sorted[len(sorted)/2], LastMS: samples[len(samples)-1]}
	}
	return out
}

// loadingSince is when the router began starting a model, if it is.
func (o *observer) loadingSince(model string) (time.Time, bool) {
	since, ok := o.starting[model]
	return since, ok
}

func (o *observer) observeCapacity(now time.Time, at string, status *edgeStatus, add func(timelineEvent)) {
	for _, entry := range status.ModelStatuses {
		state := o.capacity[entry.ID]
		if state == nil {
			// The first verdict is the baseline.
			o.capacity[entry.ID] = &capacityState{reported: true, available: entry.Available}
			continue
		}
		if entry.Available == state.available {
			state.pending = false
			continue
		}
		if !state.pending {
			state.pending, state.since = true, now
			continue
		}
		if now.Sub(state.since) < capacitySettle {
			continue
		}
		state.available, state.pending = entry.Available, false
		if entry.Active {
			// A loaded model is admitted by definition; its verdict moving is
			// not something the operator needs to read.
			continue
		}
		severity := severityOK
		value := 1.0
		if !entry.Available {
			severity, value = severityWarn, 0
		}
		add(timelineEvent{At: at, Code: eventCapacityChanged, Severity: severity, Model: entry.ID, Detail: entry.Reason, Value: ptr(value)})
	}
}

func (o *observer) observeFailures(now time.Time, inference *edgeInference, add func(timelineEvent)) {
	for _, record := range inference.Recent {
		if record.Status < 400 && record.Finish != "error" {
			continue
		}
		key := record.StartedAt + "|" + record.Model + "|" + record.Route
		if _, seen := o.failures[key]; seen {
			continue
		}
		o.failures[key] = now
		at := record.StartedAt
		if at == "" {
			at = now.UTC().Format(time.RFC3339Nano)
		}
		add(timelineEvent{At: at, Code: eventRequestFailed, Severity: severityDanger, Model: record.Model,
			Detail: strings.TrimPrefix(record.Route, "/"), Value: ptr(float64(record.Status))})
	}
	if len(o.failures) > failureMemory {
		cutoff := now.Add(-time.Hour)
		for key, seen := range o.failures {
			if seen.Before(cutoff) {
				delete(o.failures, key)
			}
		}
	}
}

func (o *observer) observeExternal(at string, sources []inferenceSource, add func(timelineEvent)) {
	present := make(map[string]bool)
	for index := range sources {
		source := &sources[index]
		if !holdsModel(source) {
			continue
		}
		present[source.ID] = true
		if _, known := o.external[source.ID]; known {
			continue
		}
		o.external[source.ID] = source.Label
		event := timelineEvent{At: at, Code: eventExternalStarted, Severity: severityInfo, Source: source.Label}
		if len(source.Models) > 0 {
			event.Model = source.Models[0].ID
		}
		add(event)
	}
	for id, label := range o.external {
		if present[id] {
			continue
		}
		delete(o.external, id)
		add(timelineEvent{At: at, Code: eventExternalStopped, Severity: severityNeutral, Source: label})
	}
}
