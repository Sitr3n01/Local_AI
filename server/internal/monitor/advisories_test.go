package monitor

import (
	"encoding/json"
	"net/http"
	"strings"
	"testing"
	"time"
)

// The situation found on 2026-11-27: a screen recorder on the video engine,
// holding 1.5 GiB, and a desktop using twice the VRAM the edge reserves.
func recorderSample() hardwareSample {
	return hardwareSample{
		VRAMDedicatedMiB: ptr(6240),
		GPUProcesses: []gpuProcess{
			{PID: 1, Name: "AMDRSServ.exe", VRAMDedicatedMiB: 1536, GPUUtil: ptr(45), VideoUtil: ptr(45)},
			{PID: 2, Name: "dwm.exe", VRAMDedicatedMiB: 1228},
			{PID: 3, Name: "Unity.exe", VRAMDedicatedMiB: 1100},
			{PID: 4, Name: "llama-server.exe", VRAMDedicatedMiB: 9000, VideoUtil: ptr(30)},
			{PID: 5, Name: "LM Studio.exe", Tool: "lm-studio", VRAMDedicatedMiB: 2000},
		},
	}
}

func reserveStatus() *edgeStatus {
	return &edgeStatus{Capacity: edgeCapacity{ReserveVRAMGiB: 3}}
}

func codesOf(list []advisoryCandidate) string {
	out := make([]string, 0, len(list))
	for _, candidate := range list {
		out = append(out, candidate.Code+":"+candidate.Process)
	}
	return strings.Join(out, ",")
}

func TestAdvisoryCandidatesNameTheRecorderAndTheDesktopsHolders(t *testing.T) {
	candidates := advisoryCandidates(advisoryInputs{sample: recorderSample(), status: reserveStatus(), reachable: true})
	got := codesOf(candidates)
	want := "gpu_video_engine:AMDRSServ.exe,desktop_vram_over_reserve:"
	if got != want {
		t.Fatalf("candidates = %s\nwant %s", got, want)
	}
	// A browser or a game holding a gibibyte is normal; it is named only as
	// one of the programs behind a desktop over its reserve.
	holders := candidates[1].Holders
	if len(holders) != desktopHolders || holders[0].Name != "AMDRSServ.exe" || holders[2].Name != "Unity.exe" {
		t.Fatalf("holders = %+v", holders)
	}
}

func TestAdvisoryCandidatesLeaveTheModelAndKnownToolsAlone(t *testing.T) {
	for _, candidate := range advisoryCandidates(advisoryInputs{sample: recorderSample(), status: reserveStatus(), reachable: true}) {
		switch strings.ToLower(candidate.Process) {
		case "llama-server.exe", "lm studio.exe":
			t.Errorf("%s was flagged: %+v", candidate.Process, candidate)
		}
	}
}

// The model's own VRAM is not the desktop's: with the model loaded the same
// card is not over its reserve.
func TestDesktopVRAMExcludesTheModelProcess(t *testing.T) {
	sample := hardwareSample{VRAMDedicatedMiB: ptr(15000), ModelProcess: &processSample{VRAMDedicatedMiB: ptr(11800)}}
	for _, candidate := range advisoryCandidates(advisoryInputs{sample: sample, status: reserveStatus(), reachable: true}) {
		if candidate.Code == advisoryDesktopVRAM {
			t.Fatalf("the model's VRAM counted as the desktop's: %+v", candidate)
		}
	}
}

func TestAdvisoryCandidatesForPagingHeatAndAStaleStatus(t *testing.T) {
	status := reserveStatus()
	status.GPUMemory.State = "pressured"
	age := int64(12000)
	sample := hardwareSample{GPUHotspotC: ptr(97), VRAMSharedMiB: ptr(1900)}
	got := codesOf(advisoryCandidates(advisoryInputs{sample: sample, status: status, reachable: true, statusAgeMS: &age}))
	if got != "vram_paging:,gpu_hot:,edge_status_stale:" {
		t.Fatalf("candidates = %s", got)
	}
}

// A condition is raised only after it has held, and cleared only after it has
// been gone for a while; both moments are timeline events.
func TestAdvisoryTrackerHoldsBeforeRaisingAndBeforeClearing(t *testing.T) {
	var tracker advisoryTracker
	log := &eventLog{}
	now := time.Date(2026, 11, 27, 0, 0, 0, 0, time.UTC)
	var recorder []advisoryCandidate
	for _, candidate := range advisoryCandidates(advisoryInputs{sample: recorderSample()}) {
		if candidate.Code == advisoryVideoEngine {
			recorder = append(recorder, candidate)
		}
	}
	for second := 0; second < 30; second++ {
		if raised := tracker.update(now.Add(time.Duration(second)*time.Second), recorder, log.add); len(raised) != 0 {
			t.Fatalf("raised after %d s: %+v", second, raised)
		}
	}
	raised := tracker.update(now.Add(30*time.Second), recorder, log.add)
	if len(raised) != 1 || raised[0].Code != advisoryVideoEngine || raised[0].Since == "" {
		t.Fatalf("raised = %+v", raised)
	}
	if len(log.events) != 1 || log.events[0].Code != eventAdvisoryRaised || log.events[0].Detail != advisoryVideoEngine || log.events[0].Source != "AMDRSServ.exe" {
		t.Fatalf("events = %+v", log.events)
	}
	// Gone for a moment: still raised.
	if still := tracker.update(now.Add(31*time.Second), nil, log.add); len(still) != 1 {
		t.Fatalf("cleared at once: %+v", still)
	}
	if still := tracker.update(now.Add(35*time.Second), nil, log.add); len(still) != 1 {
		t.Fatalf("cleared before the hold: %+v", still)
	}
	if cleared := tracker.update(now.Add(42*time.Second), nil, log.add); len(cleared) != 0 {
		t.Fatalf("not cleared: %+v", cleared)
	}
	if last := log.events[len(log.events)-1]; last.Code != eventAdvisoryCleared || last.Detail != advisoryVideoEngine {
		t.Fatalf("clear event = %+v", last)
	}
}

func TestAdvisoriesComeMostSevereFirst(t *testing.T) {
	var tracker advisoryTracker
	now := time.Date(2026, 11, 27, 0, 0, 0, 0, time.UTC)
	candidates := []advisoryCandidate{
		{advisory: advisory{Code: advisoryEdgeStale, Severity: severityWarn}},
		{advisory: advisory{Code: advisoryVRAMPaging, Severity: severityDanger}},
	}
	raised := tracker.update(now, candidates, func(timelineEvent) {})
	if len(raised) != 2 || raised[0].Code != advisoryVRAMPaging {
		t.Fatalf("order = %+v", raised)
	}
}

func TestEngineKindsSortDriverNames(t *testing.T) {
	cases := map[string]string{"3D": "3d", "Compute 0": "compute", "VideoEncode": "video", "Video Codec Engine": "video", "Copy": "copy", "Security": "other"}
	for name, want := range cases {
		if got := engineKind(name); got != want {
			t.Errorf("engineKind(%q) = %s, want %s", name, got, want)
		}
	}
	adapter := "luid_0x00000000_0x0001A805_phys_0"
	engines := map[string]float64{
		"pid_10_" + adapter + "_eng_0_engtype_Compute 0":           60,
		"pid_11_" + adapter + "_eng_0_engtype_Compute 0":           37,
		"pid_20_" + adapter + "_eng_5_engtype_Video Codec Engine":  45,
		"pid_10_" + adapter + "_eng_1_engtype_3D":                  2,
		"pid_30_luid_0x00000000_0x00000001_phys_0_eng_5_engtype_x": 99,
	}
	kinds := engineKinds(engines, adapter)
	if kinds["compute"] != 97 || kinds["video"] != 45 || kinds["3d"] != 2 {
		t.Fatalf("kinds = %v", kinds)
	}
	video := videoByPID(engines, adapter)
	if len(video) != 1 || video[20] != 45 {
		t.Fatalf("video by pid = %v", video)
	}
}

func TestTopMemoryConsumersGroupByImageAndRankByWorkingSet(t *testing.T) {
	table := map[uint32]procEntry{
		1: {PID: 1, Exe: "firefox.exe"}, 2: {PID: 2, Exe: "firefox.exe"}, 3: {PID: 3, Exe: "Unity.exe"},
		4: {PID: 4, Exe: "small.exe"}, 5: {PID: 5, Exe: ""},
	}
	readings := map[uint32]processMemoryReading{
		1: {workingSet: 2e9, private: 1e9}, 2: {workingSet: 1.1e9, private: 0.5e9},
		3: {workingSet: 5.2e9, private: 5e9}, 4: {workingSet: 1e6}, 5: {workingSet: 9e9},
	}
	got := topMemoryConsumers(table, readings, 2)
	if len(got) != 2 || got[0].Name != "Unity.exe" || got[1].Name != "firefox.exe" || got[1].Count != 2 || got[1].WorkingSetBytes != 3.1e9 {
		t.Fatalf("consumers = %+v", got)
	}
}

func progressStatus() *edgeStatus {
	required, physical := 14.39, 15.27
	return &edgeStatus{
		ActiveModel: "qwen",
		ModelStatuses: []edgeModelStatus{{
			ID: "qwen", Active: true, ProcessState: "starting",
			Artifact: edgeArtifact{Bytes: func() *int64 { n := int64(13_000_000_000); return &n }()},
			Capacity: edgeCapacity{RequiredVRAMGiB: &required, ReserveVRAMGiB: 3, RequiredPhysicalGiB: &physical, ReservePhysicalGiB: 2},
		}},
	}
}

// While the router starts a model, its process's VRAM against the manifest's
// marginal peak says how far along it is; it never reads as done before the
// router says so.
func TestDescribeLoadMeasuresTheModelProcessAgainstItsPeak(t *testing.T) {
	now := time.Date(2026, 11, 27, 0, 13, 40, 0, time.UTC)
	started := now.Add(-24 * time.Second)
	sample := hardwareSample{ModelProcess: &processSample{VRAMDedicatedMiB: ptr(0.62 * 11.39 * 1024)}}
	running := &operationView{Action: actionSwitch, Model: "qwen", Replaces: "gemma", State: stateRunning}
	progress := describeLoad(now, progressStatus(), sample, running,
		func(string) (time.Time, bool) { return started, true }, map[string]loadStat{"qwen": {Count: 2, MedianMS: 39000}})
	if progress == nil || progress.Stage != stageLoading || progress.Replaces != "gemma" || progress.ElapsedMS != 24000 {
		t.Fatalf("progress = %+v", progress)
	}
	if progress.Ratio == nil || *progress.Ratio < 0.61 || *progress.Ratio > 0.63 {
		t.Fatalf("ratio = %v", progress.Ratio)
	}
	if progress.TypicalMS == nil || *progress.TypicalMS != 39000 || progress.Samples != 2 {
		t.Fatalf("typical = %v (%d)", progress.TypicalMS, progress.Samples)
	}
	if progress.ArtifactBytes == nil || progress.RAMTargetBytes != nil {
		t.Fatalf("a model held on the card got a RAM target: %+v", progress)
	}

	full := hardwareSample{ModelProcess: &processSample{VRAMDedicatedMiB: ptr(20000)}}
	if capped := describeLoad(now, progressStatus(), full, nil, func(string) (time.Time, bool) { return time.Time{}, false }, nil); *capped.Ratio != maxLoadRatio {
		t.Fatalf("an over-full load read as %v", *capped.Ratio)
	}
}

func TestDescribeLoadFollowsTheOperationBeforeTheRouterStarts(t *testing.T) {
	now := time.Date(2026, 11, 27, 0, 13, 20, 0, time.UTC)
	status := &edgeStatus{ActiveModel: "gemma", ModelStatuses: []edgeModelStatus{{ID: "gemma", Active: true, ProcessState: "ready"}}}
	running := &operationView{Action: actionSwitch, Model: "qwen", Replaces: "gemma", State: stateRunning,
		ConfirmedAt: now.Add(-2 * time.Second).Format(time.RFC3339Nano)}
	never := func(string) (time.Time, bool) { return time.Time{}, false }
	progress := describeLoad(now, status, hardwareSample{}, running, never, nil)
	if progress == nil || progress.Stage != stageUnloading || progress.Model != "qwen" || progress.ElapsedMS != 2000 {
		t.Fatalf("progress = %+v", progress)
	}
	status.ActiveModel = ""
	if loading := describeLoad(now, status, hardwareSample{}, running, never, nil); loading == nil || loading.Stage != stageLoading {
		t.Fatalf("between models = %+v", loading)
	}
	status.ActiveModel = "qwen"
	if done := describeLoad(now, status, hardwareSample{}, running, never, nil); done != nil {
		t.Fatalf("a loaded model still has progress: %+v", done)
	}
	if idle := describeLoad(now, status, hardwareSample{}, nil, never, nil); idle != nil {
		t.Fatalf("nothing happening has progress: %+v", idle)
	}
}

func TestLongHistoryAveragesTenSamplesAndKeepsAnHour(t *testing.T) {
	var history longHistory
	start := time.Date(2026, 11, 27, 0, 0, 0, 0, time.UTC)
	for second := 0; second < (longLength+3)*longEvery; second++ {
		value := float64(second % longEvery)
		history.add(start.Add(time.Duration(second)*time.Second), map[string]*float64{"gpu_util": &value})
	}
	view := history.view()
	gpu := view.Series["gpu_util"]
	if len(gpu.Avg) != longLength || view.IntervalMS != 10000 {
		t.Fatalf("points = %d, interval = %d", len(gpu.Avg), view.IntervalMS)
	}
	if *gpu.Avg[0] != 4.5 || *gpu.Max[0] != 9 {
		t.Fatalf("first point = %v / %v", *gpu.Avg[0], *gpu.Max[0])
	}
	if power := view.Series["power_w"]; len(power.Avg) != longLength || power.Avg[0] != nil {
		t.Fatalf("a series with no readings = %d points, first %v", len(power.Avg), power.Avg[0])
	}
	encoded, err := json.Marshal(view)
	if err != nil || !strings.Contains(string(encoded), `"tokens_per_second":{"avg":[`) {
		t.Fatalf("encoded = %.120s (%v)", encoded, err)
	}
}

func TestRequestBookAccumulatesBeyondTheEdgesRing(t *testing.T) {
	var book requestBook
	base := time.Date(2026, 11, 27, 0, 0, 0, 0, time.UTC)
	record := func(minute int, output int64) meteredRequest {
		return meteredRequest{SourceID: "cia-edge", Model: "qwen", Route: "/v1/chat/completions",
			StartedAt: base.Add(time.Duration(minute) * time.Minute).Format(time.RFC3339Nano), OutputTokens: &output}
	}
	for minute := 0; minute < requestBookLength+40; minute += 10 {
		batch := []meteredRequest{}
		for offset := 9; offset >= 0; offset-- {
			batch = append(batch, record(minute+offset, 1))
		}
		book.merge(batch)
	}
	all := book.all()
	if len(all) != requestBookLength {
		t.Fatalf("kept %d", len(all))
	}
	newest := ((requestBookLength+40-1)/10)*10 + 9
	if !strings.HasPrefix(all[0].StartedAt, base.Add(time.Duration(newest)*time.Minute).Format("2006-01-02T15:04")) {
		t.Fatalf("newest = %s", all[0].StartedAt)
	}
	// A record seen again carries its newer numbers and is not duplicated.
	book.merge([]meteredRequest{record(newest, 99)})
	again := book.all()
	if len(again) != requestBookLength || *again[0].OutputTokens != 99 {
		t.Fatalf("after an update: %d records, newest output %d", len(again), *again[0].OutputTokens)
	}
}

func TestHistoryAndRequestRoutesAreReadOnlyJSON(t *testing.T) {
	handler := newTestHandler(t, true)
	for _, path := range []string{"/api/history", "/api/requests"} {
		response := get(handler, http.MethodGet, testListen, path, nil)
		if response.Code != http.StatusOK || !strings.HasPrefix(response.Header().Get("Content-Type"), "application/json") ||
			response.Header().Get("Cache-Control") != "no-store" || !json.Valid(response.Body.Bytes()) {
			t.Fatalf("GET %s = %d %q %q", path, response.Code, response.Header().Get("Content-Type"), response.Body.String())
		}
		if code := get(handler, http.MethodPost, testListen, path, nil).Code; code != http.StatusMethodNotAllowed {
			t.Fatalf("POST %s = %d", path, code)
		}
	}
}
