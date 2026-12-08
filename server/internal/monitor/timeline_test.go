package monitor

import (
	"encoding/json"
	"strings"
	"testing"
	"time"
)

func statusWith(active string, starting string) *edgeStatus {
	status := &edgeStatus{Version: "v-test", ActiveModel: active}
	for _, id := range []string{"gemma", "qwen"} {
		entry := edgeModelStatus{ID: id, Available: true, ProcessState: "stopped"}
		if id == active {
			entry.Active = true
			entry.ProcessState = "ready"
		}
		if id == starting {
			entry.Active = true
			entry.ProcessState = "starting"
		}
		status.ModelStatuses = append(status.ModelStatuses, entry)
	}
	return status
}

type eventLog struct{ events []timelineEvent }

func (l *eventLog) add(event timelineEvent) { l.events = append(l.events, event) }

func (l *eventLog) codes() string {
	codes := make([]string, 0, len(l.events))
	for _, event := range l.events {
		codes = append(codes, event.Code+":"+event.Model+event.Source)
	}
	return strings.Join(codes, ",")
}

// A switch seen through the router's states: the old model goes, the new one
// starts, and when it is ready the load is reported with its duration and the
// duration becomes the model's typical load.
func TestObserverReportsASwitchAndRemembersTheLoadTime(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	start := time.Date(2026, 11, 27, 0, 13, 0, 0, time.UTC)
	op := &operationView{Action: actionSwitch, Model: "qwen", State: stateRunning}

	observer.observe(start, true, statusWith("gemma", ""), nil, nil, nil, log.add)
	if len(log.events) != 0 {
		t.Fatalf("the first sample is a baseline, got %s", log.codes())
	}
	observer.observe(start.Add(3*time.Second), true, statusWith("qwen", "qwen"), nil, nil, op, log.add)
	if got := log.codes(); got != "model_loading:qwen,model_unloaded:gemma" {
		t.Fatalf("while starting = %s", got)
	}
	if log.events[0].Detail != "operation" {
		t.Fatalf("a load the operator asked for was attributed to %q", log.events[0].Detail)
	}
	if _, ok := observer.loadingSince("qwen"); !ok {
		t.Fatal("the start of the load was not remembered")
	}
	observer.observe(start.Add(41*time.Second), true, statusWith("qwen", ""), nil, nil, op, log.add)
	last := log.events[len(log.events)-1]
	if last.Code != eventModelLoaded || last.Model != "qwen" || last.Value == nil || *last.Value != 38000 {
		t.Fatalf("loaded event = %+v", last)
	}
	stats := observer.loadStats()["qwen"]
	if stats.Count != 1 || stats.MedianMS != 38000 || stats.LastMS != 38000 {
		t.Fatalf("load stats = %+v", stats)
	}
}

// A model that loads between two samples is still reported, without a time it
// could not measure; a request rather than an operation set it off.
func TestObserverReportsALoadItDidNotSeeStart(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	observer.observe(now, true, statusWith("", ""), nil, nil, nil, log.add)
	observer.observe(now.Add(2*time.Second), true, statusWith("gemma", ""), nil, nil, nil, log.add)
	if len(log.events) != 1 || log.events[0].Code != eventModelLoaded || log.events[0].Value != nil || log.events[0].Detail != "request" {
		t.Fatalf("events = %+v", log.events)
	}
}

func TestObserverReportsTheEdgeGoingAndComing(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	observer.observe(now, true, statusWith("", ""), nil, nil, nil, log.add)
	observer.observe(now.Add(time.Second), false, nil, nil, nil, nil, log.add)
	observer.observe(now.Add(2*time.Second), true, statusWith("", ""), nil, nil, nil, log.add)
	if got := log.codes(); got != "edge_down:,edge_up:" {
		t.Fatalf("events = %s", got)
	}
	if log.events[1].Detail != "v-test" {
		t.Fatalf("edge_up did not carry the version: %+v", log.events[1])
	}
}

// A model a gibibyte from its limit flips with every browser tab; only a
// verdict that holds is an event.
func TestObserverWaitsForACapacityChangeToSettle(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	status := statusWith("", "")
	observer.observe(now, true, status, nil, nil, nil, log.add)
	refused := statusWith("", "")
	refused.ModelStatuses[1].Available = false
	refused.ModelStatuses[1].Reason = "insufficient_physical_memory"
	observer.observe(now.Add(time.Second), true, refused, nil, nil, nil, log.add)
	observer.observe(now.Add(5*time.Second), true, status, nil, nil, nil, log.add)
	observer.observe(now.Add(6*time.Second), true, refused, nil, nil, nil, log.add)
	if len(log.events) != 0 {
		t.Fatalf("a flapping verdict became events: %s", log.codes())
	}
	observer.observe(now.Add(22*time.Second), true, refused, nil, nil, nil, log.add)
	if len(log.events) != 1 || log.events[0].Code != eventCapacityChanged || log.events[0].Model != "qwen" ||
		log.events[0].Detail != "insufficient_physical_memory" || *log.events[0].Value != 0 {
		t.Fatalf("events = %+v", log.events)
	}
}

func TestObserverReportsEachFailedRequestOnce(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	inference := &edgeInference{Recent: []edgeRecord{
		{StartedAt: "2026-11-27T00:41:22Z", Model: "qwen", Route: "/v1/chat/completions", Status: 503, Finish: "error"},
		{StartedAt: "2026-11-27T00:40:00Z", Model: "gemma", Route: "/v1/messages", Status: 200, Finish: "stop"},
	}}
	observer.observe(now, true, statusWith("", ""), inference, nil, nil, log.add)
	observer.observe(now.Add(time.Second), true, statusWith("", ""), inference, nil, nil, log.add)
	if len(log.events) != 1 || log.events[0].Code != eventRequestFailed || *log.events[0].Value != 503 || log.events[0].At != "2026-11-27T00:41:22Z" {
		t.Fatalf("events = %+v", log.events)
	}
}

func TestObserverReportsAnotherToolTakingAndReleasingAModel(t *testing.T) {
	observer := newObserver()
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	holding := []inferenceSource{{ID: "lm-studio", Label: "LM Studio", Models: []sourceModel{{ID: "phi"}}}}
	observer.observe(now, true, statusWith("", ""), nil, holding, nil, log.add)
	observer.observe(now.Add(time.Second), true, statusWith("", ""), nil, nil, nil, log.add)
	if got := log.codes(); got != "external_started:phiLM Studio,external_stopped:LM Studio" {
		t.Fatalf("events = %s", got)
	}
}

func TestTimelineKeepsTheNewestAndReturnsThemFirst(t *testing.T) {
	var line timeline
	for index := 0; index < timelineLength+20; index++ {
		line.add(timelineEvent{Code: eventOpRequested, Value: ptr(float64(index))})
	}
	recent := line.recent(3)
	if len(recent) != 3 || *recent[0].Value != float64(timelineLength+19) || *recent[2].Value != float64(timelineLength+17) {
		t.Fatalf("recent = %+v", recent)
	}
	if all := line.recent(1000); len(all) != timelineLength {
		t.Fatalf("kept %d events, want %d", len(all), timelineLength)
	}
}

func TestOperationEventsCarryCodesNotText(t *testing.T) {
	now := time.Date(2026, 11, 27, 1, 0, 0, 0, time.UTC)
	duration := int64(38000)
	cases := map[string]operationView{
		eventOpRequested: {Action: actionSwitch, Model: "qwen", State: stateAwaitingConfirmation},
		eventOpConfirmed: {Action: actionSwitch, Model: "qwen", State: stateRunning},
		eventOpSucceeded: {Action: actionSwitch, Model: "qwen", State: stateSucceeded, DurationMS: &duration},
		eventOpFailed:    {Action: actionUnload, Model: "qwen", State: stateFailed, Error: "admin_timeout"},
		eventOpDeclined:  {Action: actionSwitch, Model: "qwen", State: stateDeclined},
		eventOpExpired:   {Action: actionSwitch, Model: "qwen", State: stateExpired},
	}
	for want, view := range cases {
		event := operationEvent(view, now)
		if event.Code != want {
			t.Errorf("%s became %s", view.State, event.Code)
		}
	}
	if failed := operationEvent(cases[eventOpFailed], now); failed.Detail != "unload:admin_timeout" {
		t.Errorf("failure detail = %q", failed.Detail)
	}
	if succeeded := operationEvent(cases[eventOpSucceeded], now); succeeded.Value == nil || *succeeded.Value != 38000 {
		t.Errorf("success value = %v", succeeded.Value)
	}
}

// A finished operation stays readable after the next one starts, newest first,
// with the times the page needs for its countdown and its result.
func TestControllerKeepsAHistoryOfFinishedOperations(t *testing.T) {
	clock := time.Date(2026, 11, 27, 0, 13, 0, 0, time.UTC)
	var heard []string
	control := &controller{
		now:    func() time.Time { return clock },
		log:    func(string, map[string]any) {},
		notify: func(view operationView) { heard = append(heard, view.State) },
	}
	first := &operationView{ID: "op-1", Action: actionSwitch, Model: "qwen", State: stateAwaitingConfirmation}
	control.current, control.pending = first, true
	control.setState(first, stateRunning)
	clock = clock.Add(38 * time.Second)
	control.finish(first, stateSucceeded, "")
	second := &operationView{ID: "op-2", Action: actionUnload, Model: "qwen", State: stateAwaitingConfirmation}
	control.current, control.pending = second, true
	control.finish(second, stateDeclined, "")

	view := control.view()
	if len(view.History) != 2 || view.History[0].ID != "op-2" || view.History[1].ID != "op-1" {
		t.Fatalf("history = %+v", view.History)
	}
	if got := view.History[1]; got.ConfirmedAt == "" || got.DurationMS == nil || *got.DurationMS != 38000 {
		t.Fatalf("succeeded operation = %+v", got)
	}
	if got := view.History[0]; got.DurationMS != nil {
		t.Fatalf("a declined operation claimed a duration: %+v", got)
	}
	if strings.Join(heard, ",") != "running,succeeded,declined" {
		t.Fatalf("notify heard %v", heard)
	}
	if control.running() != nil {
		t.Fatal("a finished operation was reported as running")
	}
}

func TestControllerHistoryIsBounded(t *testing.T) {
	control := &controller{now: time.Now, log: func(string, map[string]any) {}}
	for index := 0; index < operationHistory+5; index++ {
		operation := &operationView{ID: "op", Action: actionUnload, State: stateRunning}
		control.current, control.pending = operation, true
		control.finish(operation, stateSucceeded, "")
	}
	if len(control.history) != operationHistory {
		t.Fatalf("kept %d operations", len(control.history))
	}
	if shown := control.view().History; len(shown) != historyShown {
		t.Fatalf("snapshot carries %d operations", len(shown))
	}
}

func TestNewSnapshotFieldsAreAlwaysArrays(t *testing.T) {
	collector, _ := newTestCollector(t, fakeEdge(t, serveInference(inferenceJSON)), &fakeSampler{})
	collector.tick(t.Context())
	_, raw := decodeSnapshot(t, collector)
	for _, field := range []string{`"timeline":[`, `"advisories":[`, `"history":[`} {
		if !strings.Contains(raw, field) {
			t.Errorf("snapshot lacks %s", field)
		}
	}
	var decoded map[string]json.RawMessage
	if err := json.Unmarshal([]byte(raw), &decoded); err != nil {
		t.Fatal(err)
	}
	if string(decoded["load_stats"]) == "null" {
		t.Error("load_stats is null")
	}
}
