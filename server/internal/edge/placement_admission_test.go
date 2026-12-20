package edge

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"gopkg.in/yaml.v3"
)

func alternativeModel() Model {
	m := tieredTestModel("alternative", k32, k64, k128)
	m.PreloadTier = "32k"
	m.DeviceVRAMGiB, m.UsableVRAMGiB = floatPointer(16), floatPointer(13)
	base := &m.Tiers[0]
	base.PeakRAMGiB = floatPointer(10)
	base.PeakVRAMGiB = floatPointer(8)
	fast := *base
	fast.Measured = true
	fast.Variant, fast.Key = "fast", base.Key+"--fast"
	fast.PeakCommitGiB, fast.PeakRAMGiB, fast.PeakVRAMGiB = floatPointer(12), floatPointer(12), floatPointer(11)
	layers, ubatch := 2, 1024
	fast.Profile = &ProfileSummary{MoEOffload: &MoEOffloadSummary{CPULayers: &layers}, UBatchSize: &ubatch}
	read := fast
	read.Variant, read.Key = "read", base.Key+"--read"
	read.PeakCommitGiB, read.PeakRAMGiB, read.PeakVRAMGiB = floatPointer(9), floatPointer(10), floatPointer(10)
	base.Variants = []Tier{fast, read}
	return m
}

func TestPlacementAlternativesRespectAllBudgets(t *testing.T) {
	m := alternativeModel()
	cfg := DefaultConfig()
	cfg.Models = []Model{m}
	s := &Server{cfg: cfg}
	for _, tc := range []struct {
		name                 string
		desktop, ram, commit float64
		want                 string
	}{
		{"exact fit", 2048, 14, 16, "fast"},
		{"desktop", 2049, 14, 16, "read"},
		{"physical", 2048, 13.99, 16, "read"},
		{"commit", 2048, 14, 15.99, "read"},
		{"base", 3073, 14, 16, ""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			sample := admissionSample{memory: memorySnapshot{CommitGiB: tc.commit, PhysicalGiB: tc.ram}, gpu: adapter(tc.desktop)}
			c := s.controlChoice(m, sample)
			if c.tier.Name != "32k" || !c.capacity.Available || c.capacity.Variant != tc.want || c.view.Variant != tc.want {
				t.Fatalf("choice=%+v", c.capacity)
			}
		})
	}
	sample := admissionSample{memory: memorySnapshot{CommitGiB: 40, PhysicalGiB: 20}, gpu: adapter(512)}
	for _, modify := range []func(*admissionSample){
		func(r *admissionSample) { r.gpuErr = errGPUMemoryUnavailable },
		func(r *admissionSample) { r.gpu.SharedMiB = gpuSharedFloorMiB },
		func(r *admissionSample) { r.gpu.SharedUnknown = true },
		func(r *admissionSample) { r.err = errCapacityUnavailable },
	} {
		v := sample
		modify(&v)
		if c := s.controlChoice(m, v); c.tier.Variant != "" {
			t.Errorf("picked %q on an unreliable sample", c.tier.Key)
		}
	}
	s.cfg.VRAMAdmission = false
	if c := s.controlChoice(m, sample); c.tier.Key != "alternative--32k" {
		t.Errorf("live admission off chose %q", c.tier.Key)
	}
	s.cfg.VRAMAdmission = true
	s.cfg.ContextAuto = false
	if c := s.controlChoice(m, sample); c.tier.Key != "alternative--128k" {
		t.Errorf("auto off chose %q", c.tier.Key)
	}
	if req := parseContextRequest("32k--fast", m); req.Manual || !req.Unknown {
		t.Fatal("private suffix selected through a public header")
	}
	if _, _, ok := routerKeyOf(cfg.Models, "alternative--32k--typo"); ok {
		t.Fatal("unknown router key accepted")
	}
}

func TestVariantLimitOnlyRestrictsColdAlternatives(t *testing.T) {
	m := alternativeModel()
	m.VariantVRAMGiB = floatPointer(12.25)
	cfg := DefaultConfig()
	cfg.Models = []Model{m}
	s := &Server{cfg: cfg}
	for _, tc := range []struct {
		desktop float64
		name    string
		limit   float64
	}{{1280, "fast", 12.25}, {1281, "read", 12.25}, {2304, "read", 12.25}, {2305, "", 13}, {5632, "", 13}} {
		sample := admissionSample{gpu: adapter(tc.desktop), memory: memorySnapshot{PhysicalGiB: 22, CommitGiB: 50}}
		c := s.controlChoice(m, sample)
		if c.tier.Name != "32k" || c.tier.Variant != tc.name || !c.capacity.Available || c.view.UsableVRAMGiB == nil || *c.view.UsableVRAMGiB != tc.limit {
			t.Errorf("desktop=%v got %+v with limit %v", tc.desktop, c.capacity, c.view.UsableVRAMGiB)
		}
	}
	if *m.UsableVRAMGiB != 13 {
		t.Fatal("variant limit overwrote the runtime's base limit")
	}
}

func TestPlacementAdminChatStatusAndUnloadAgree(t *testing.T) {
	m := alternativeModel()
	m.Runtime.ID = "reference"
	m.Tiers[0].Variants[0].Runtime = &RuntimeSummary{ID: "other-build"}
	r := newFakeRouter(t, m)
	s, _ := newTierServer(t, r, nil, m)
	s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(1024), nil }
	want := "alternative--32k--fast"
	if _, failure := s.performModelControl(context.Background(), m.ID, "load"); failure != nil || r.runningKey() != want {
		t.Fatalf("load=%v, key=%q", failure, r.runningKey())
	}
	s.memoryStatus = fixedMemory(2, 1)
	s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(15500), nil }
	s.gpuCache.at = time.Time{}
	got := post(t, s, "/v1/chat/completions", promptBody(m.ID, 4096, ""), nil)
	if got.Code != 200 || contextHeaders(got) != "32k/32768/none" || r.runningKey() != want || len(r.log()) != 2 {
		t.Fatalf("chat=%d headers=%s log=%v", got.Code, contextHeaders(got), r.log())
	}
	record := s.inference.snapshot(gateSnapshot{}).Recent[0]
	if record.Tier != "32k" || record.Variant != "fast" || record.RuntimeID != "other-build" || record.ColdStart {
		t.Fatalf("record=%+v", record)
	}
	res := controlRequest(t, s.ControlHandler(), http.MethodGet, "/api/v1/status", nil)
	var status struct {
		Runtimes []RuntimeSummary `json:"runtimes"`
		Models   []struct {
			Runtime  RuntimeSummary `json:"runtime"`
			Loaded   string         `json:"loaded_tier"`
			Capacity capacityStatus `json:"capacity"`
			Profile  ProfileSummary `json:"profile"`
		} `json:"model_statuses"`
	}
	if err := json.Unmarshal(res.Body.Bytes(), &status); err != nil || len(status.Models) != 1 {
		t.Fatalf("status=%s", res.Body.String())
	}
	st := status.Models[0]
	if st.Runtime.ID != "other-build" || len(status.Runtimes) != 2 || status.Runtimes[0].ID != "reference" || status.Runtimes[1].ID != "other-build" {
		t.Fatalf("runtime attribution=%+v", status)
	}
	if st.Loaded != "32k" || st.Capacity.TierReasons["32k"] != "available" || !st.Capacity.ModelRunning || st.Capacity.Variant != "fast" || *st.Profile.MoEOffload.CPULayers != 2 || *st.Profile.UBatchSize != 1024 || strings.Contains(res.Body.String(), "32k--fast") {
		t.Fatalf("status=%+v", st)
	}
	if _, failure := s.performModelControl(context.Background(), m.ID, "unload"); failure != nil || r.log()[2] != "unload:"+want {
		t.Fatalf("unload=%v log=%v", failure, r.log())
	}
}

func TestUncertainRouterStateCannotReplaceAHotVariant(t *testing.T) {
	m := alternativeModel()
	for _, condition := range []string{"upstream unavailable", "bare model ID", "obsolete key", "conflicting slots", "bare then known", "known then bare"} {
		t.Run(condition, func(t *testing.T) {
			r := newFakeRouter(t, m)
			old := m.Tiers[0].Variants[0].Key
			r.setRunning(old)
			handler := http.HandlerFunc(func(w http.ResponseWriter, req *http.Request) {
				if req.URL.Path != "/running" {
					r.ServeHTTP(w, req)
					return
				}
				if condition == "upstream unavailable" {
					http.Error(w, "unavailable", http.StatusBadGateway)
					return
				}
				keys := map[string][]string{
					"bare model ID":     {m.ID},
					"obsolete key":      {m.ID + "--32k--old"},
					"conflicting slots": {old, m.Tiers[0].Key, old},
					"bare then known":   {m.ID, old},
					"known then bare":   {old, m.ID},
				}
				var running []map[string]string
				for _, key := range keys[condition] {
					running = append(running, map[string]string{"model": key, "state": "ready"})
				}
				_ = json.NewEncoder(w).Encode(map[string]any{"running": running})
			})
			s, _ := newTierServer(t, handler, nil, m)
			s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(1024), nil }
			sample := s.admissionReading(s.routerSnapshot(t.Context()), false)
			if c := s.statusChoice(m, sample).capacity; c.Available || c.Measured || c.Reason != "upstream_unavailable" || len(c.TierReasons) != 0 {
				t.Fatalf("unsafe status %+v", c)
			}
			for _, op := range []string{"unload", "load", "switch"} {
				if _, failure := s.performModelControl(t.Context(), m.ID, op); failure == nil || failure.Code != "upstream_unavailable" {
					t.Fatalf("%s failure=%+v", op, failure)
				}
			}
			res := post(t, s, "/v1/chat/completions", promptBody(m.ID, 256, ""), nil)
			if res.Code != 503 || len(r.log()) != 0 || r.runningKey() != old {
				t.Fatalf("code=%d log=%v running=%q", res.Code, r.log(), r.runningKey())
			}
		})
	}
}

func TestSameWindowDifferentProcessReclaimsExactlyOnce(t *testing.T) {
	m := alternativeModel()
	running := map[string]string{m.ID: "ready"}
	loaded := map[string]string{m.ID: "32k--fast"}
	cap := capacityFromTiers(m.viewOf(m.Tiers[0]), []Model{m}, running, loaded, nil, memorySnapshot{}, nil)
	if cap.ModelRunning || *cap.ReclaimableCommitGiB != 12 || *cap.ReclaimablePhysicalGiB != 12 || reclaimableVRAMFrom([]Model{m}, running, loaded) != 11 {
		t.Fatalf("wrong reclaim %+v", cap)
	}
}

func TestRealReclaimMaySelectAConservativeAlternative(t *testing.T) {
	for _, op := range []string{"switch", "chat"} {
		t.Run(op, func(t *testing.T) {
			m := alternativeModel()
			other := tieredTestModel("outgoing", k32, k64)
			r := newFakeRouter(t, m, other)
			r.setRunning("outgoing--32k")
			s, _ := newTierServer(t, r, nil, m, other)
			s.gpuMemory = func() (gpuMemorySnapshot, error) {
				if r.runningKey() != "" {
					return adapter(7000), nil
				}
				return adapter(2800), nil
			}
			if op == "switch" {
				if _, err := s.performModelControl(context.Background(), m.ID, op); err != nil {
					t.Fatalf("switch=%v", err)
				}
			} else {
				if resp := post(t, s, "/v1/chat/completions", promptBody(m.ID, 3000, ""), nil); resp.Code != 200 {
					t.Fatal(resp.Body.String())
				}
			}
			if r.runningKey() != "alternative--32k--read" || strings.Count(fmt.Sprint(r.log()), "unload") != 1 {
				t.Fatalf("wrong switch sequence %v", r.log())
			}
		})
	}
}

func TestVariantManifestContract(t *testing.T) {
	const source = `id: profiled
batch_size: 2048
threads: 8
cache_ram_mib: 2048
context_shift: false
preload_tier: 32k
mmproj: {offload: true}
cache_type_k: f16
moe_offload: {cpu_all: true}
tensor_overrides: [{pattern: keep_host}]
placements:
  - name: 32k
    context_tokens: 32768
    cache_type_k: q8_0
    moe_offload: {cpu_layers: 12}
    variants:
      - name: fast
        prefer_for: {min_prompt_tokens: 6144, max_output_tokens: 256}
        ubatch_size: 1024
        cache_ram_mib: 512
        threads: 12
        moe_offload: {cpu_layers: 0}
        mmproj_offload: false
        spec_decoding: {type: draft-mtp, draft_n_max: 1, draft_n_ubatch: 64}
        resources: {peak_vram_gib: 10, peak_commit_gib: 12, peak_ram_gib: 11, provenance: measured}
  - name: 64k
    context_tokens: 65536
`
	check := func(input string) ([]Tier, error) {
		var entry manifestModel
		if err := yaml.Unmarshal([]byte(input), &entry); err != nil {
			t.Fatal(err)
		}
		return buildTiers(entry, true, nil)
	}
	tiers, err := check(source)
	if err != nil || len(tiers) != 2 || len(tiers[0].Variants) != 1 {
		t.Fatalf("tiers=%v err=%v", tiers, err)
	}
	v := tiers[0].Variants[0]
	if v.Key != "profiled--32k--fast" || !v.Measured || !v.OffloadsTensors || *v.Profile.DraftNMax != 1 || *v.Profile.MMProjOffload || v.Profile.CacheTypeK != "q8_0" || *v.Profile.MoEOffload.CPULayers != 0 {
		t.Fatalf("variant=%+v", v)
	}
	if v.PreferFor == nil || v.PreferFor.MinPromptTokens != 6144 || v.PreferFor.MaxOutputTokens != 256 || tiers[0].PreferFor != nil {
		t.Fatalf("request preference missing or leaked: %+v", v.PreferFor)
	}
	if *v.Profile.DraftNUBatch != 64 || *v.Profile.Threads != 12 || *v.CacheRAMMiB != 512 || *v.Profile.CacheRAMMiB != 512 {
		t.Fatalf("variant tuning lost: %+v", v.Profile)
	}
	if *tiers[0].CacheRAMMiB != 2048 || *tiers[0].Profile.Threads != 8 || tiers[0].Profile.DraftNUBatch != nil {
		t.Fatal("variant tuning escaped its process")
	}
	if commit, ok := requiredCommitGiB((Model{}).viewOf(v)); !ok || commit != 16.5 {
		t.Fatalf("commit including override = %v (%v)", commit, ok)
	}
	if *tiers[0].Profile.MoEOffload.CPULayers != 12 || !*tiers[0].Profile.MMProjOffload || tiers[0].Profile.DraftNMax != nil || tiers[1].Profile.CacheTypeK != "f16" {
		t.Fatal("variant changed its base or sibling")
	}
	for _, bad := range [][2]string{
		{"min_prompt_tokens: 6144", "min_prompt_tokens: 0"}, {"max_output_tokens: 256", "max_output_tokens: 30000"},
		{"max_output_tokens: 256", "max_output_tokens: 0"},
		{"preload_tier: 32k", "preload_tier: 128k"}, {"name: fast", "name: bad--id"},
		{"profiled", strings.Repeat("m", 55)}, {"context_shift: false", "context_shift: true"},
		{"provenance: measured", "provenance: estimated"}, {"peak_vram_gib: 10", "peak_vram_gib: null"},
		{"peak_vram_gib: 10", "peak_vram_gib: .nan"}, {"peak_ram_gib: 11", "peak_ram_gib: .inf"},
		{"peak_commit_gib: 12", "peak_commit_gib: .nan"},
		{"peak_commit_gib: 12", "peak_commit_gib: 0"}, {"peak_ram_gib: 11", "peak_ram_gib: -1"},
		{"ubatch_size: 1024", "ubatch_size: 256"}, {"ubatch_size: 1024", "ubatch_size: 4096"},
		{"threads: 12", "threads: 0"}, {"threads: 12", "threads: 257"},
		{"cache_ram_mib: 512", "cache_ram_mib: -1"},
		{"draft_n_ubatch: 64", "draft_n_ubatch: 0"}, {"draft_n_ubatch: 64", "draft_n_ubatch: 128"},
		{"draft_n_ubatch: 64", "draft_n_ubatch: 4096"},
		{"cpu_layers: 0", "cpu_layers: -2"}, {"draft_n_max: 1", "draft_n_max: 0"},
		{"    variants:", "    experimental: true\n    variants:"}, {"mmproj: {offload: true}", ""},
		{"  - name: 64k", "      - name: fast\n  - name: 64k"},
	} {
		if _, err := check(strings.Replace(source, bad[0], bad[1], 1)); err == nil {
			t.Errorf("accepted %q -> %q", bad[0], bad[1])
		}
	}
}

func TestFirstTextAndDraftCountersAreIndependentOfReasoning(t *testing.T) {
	for _, mode := range []string{"chat", "responses"} {
		t.Run(mode, func(t *testing.T) {
			clock := newFakeClock()
			log := newInferenceLog(clock.Now)
			m := alternativeModel()
			m.Runtime.ID = "original"
			m.Tiers[0].Variants[0].Runtime = &RuntimeSummary{ID: "short-build"}
			track := log.begin(m.viewOf(m.Tiers[0].Variants[0]), mode, true, false)
			if got := log.snapshot(gateSnapshot{}).Live[0].RuntimeID; got != "short-build" {
				t.Fatalf("wrong starting runtime %q", got)
			}
			clock.Advance(500 * time.Millisecond)
			track.retryOn(m.viewOf(m.Tiers[1]))
			reason := inferenceChunk{Choices: []inferenceChoice{{Delta: &inferenceDelta{ReasoningContent: json.RawMessage(`"why"`)}}}}
			answer := inferenceChunk{Choices: []inferenceChoice{{Delta: &inferenceDelta{Content: json.RawMessage(`"yes"`)}}}}
			if mode == "responses" {
				reason = inferenceChunk{Type: "response.reasoning_text.delta", Delta: json.RawMessage(`"why"`)}
				answer = inferenceChunk{Type: "response.output_text.delta", Delta: json.RawMessage(`"yes"`)}
			}
			track.observe(reason)
			live := log.snapshot(gateSnapshot{}).Live[0]
			if live.RuntimeID != "original" || live.FirstTextMS != nil || *live.TTFTMS != 500 || live.Variant != "" || live.Tier != "64k" || *live.ContextTokens != 65536 || !live.ColdStart {
				t.Fatalf("live=%+v", live)
			}
			clock.Advance(time.Second)
			track.observe(answer)
			clock.Advance(time.Second)
			track.observe(answer)
			n, a := 25, 22
			track.observe(inferenceChunk{Timings: &inferenceTimings{DraftN: &n, DraftAccepted: &a}})
			track.end(200, false)
			record := log.snapshot(gateSnapshot{}).Recent[0]
			if record.RuntimeID != "original" || *record.FirstTextMS != 1500 || *record.TTFTMS != 500 || *record.DraftN != 25 || *record.DraftAccepted != 22 {
				t.Fatalf("record=%+v", record)
			}
		})
	}
}

// A smaller window can put more experts on the GPU. Check both directions
// of the RAM versus VRAM trade-off, including a manually pinned context.
func TestColdPreloadAndChatCanTradeRAMForVRAM(t *testing.T) {
	m := tieredTestModel("asymmetric", k32, k64, k128)
	m.PreloadTier = "32k"
	m.DeviceVRAMGiB, m.UsableVRAMGiB = floatPointer(16), floatPointer(12990.0/1024)
	for i := range m.Tiers {
		m.Tiers[i].PeakRAMGiB = floatPointer(15.35)
		m.Tiers[i].PeakVRAMGiB = floatPointer(9.85)
	}
	m.Tiers[2].PeakRAMGiB = floatPointer(16.06)
	m.Tiers[2].PeakVRAMGiB = floatPointer(9.59)
	for _, tc := range []struct {
		ram, desktop float64
		manual       string
		status       int
		tier         string
	}{
		{17.7, 2650, "", 200, "32k"},
		{18.5, 3500, "", 200, "128k"},
		{17.7, 3500, "", 503, ""},
		{18.5, 3500, "32k", 503, ""},
		{18.5, 3500, "128k", 200, "128k"},
		{17.7, 2650, "128k", 503, ""},
	} {
		for _, admin := range []bool{false, true} {
			if admin && tc.manual != "" {
				continue
			}
			r := newFakeRouter(t, m)
			s, _ := newTierServer(t, r, nil, m)
			s.memoryStatus = fixedMemory(40, tc.ram)
			s.memoryConsumers = nil
			s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(tc.desktop), nil }
			var code int
			if admin {
				code = controlRequest(t, s.ControlHandler(), http.MethodPost, "/api/v1/models/"+m.ID+":load", nil).Code
			} else {
				code = post(t, s, "/v1/chat/completions", promptBody(m.ID, 3000, ""), map[string]string{contextHeader: tc.manual}).Code
			}
			expected := ""
			if tc.tier != "" {
				expected = m.ID + "--" + tc.tier
			}
			if code != tc.status || r.runningKey() != expected {
				t.Errorf("%+v admin=%t got %d key=%q", tc, admin, code, r.runningKey())
			}
		}
	}
}

func TestColdPlacementBypassesStaleDashboardCounters(t *testing.T) {
	m := alternativeModel()
	r := newFakeRouter(t, m)
	s, _ := newTierServer(t, r, nil, m)
	desktop := 1000.0
	s.gpuCache.now = func() time.Time { return time.Unix(10, 0) }
	s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(desktop), nil }
	before := s.controlChoice(m, s.admissionReading(routerSnapshot{}, false))
	if before.view.Variant != "fast" {
		t.Fatal("test did not prime the cache")
	}
	desktop = 3500
	got := post(t, s, "/v1/chat/completions", promptBody(m.ID, 1000, ""), nil)
	if got.Code != 200 || r.runningKey() != m.ID+"--32k" {
		t.Fatalf("used stale counters: %v", r.log())
	}
	desktop = 5000
	if current, err := s.gpuReading(); err != nil || current.DedicatedMiB != 3500 {
		t.Fatalf("status missed the cold admission reading: %+v, %v", current, err)
	}
}

func TestOverflowRetryUsesTheAdmittedWindowAndItsProfile(t *testing.T) {
	m := alternativeModel()
	other := m.Tiers[1]
	other.Key += "--second"
	other.Variant = "second"
	other.PeakRAMGiB = floatPointer(9)
	other.Measured = true
	m.Tiers[1].Variants = []Tier{other}
	r := newFakeRouter(t, m)
	r.forceOverflow, r.forcedPrompt = 1, 35000
	s, _ := newTierServer(t, r, nil, m)
	s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(1000), nil }
	got := post(t, s, "/v1/chat/completions", promptBody(m.ID, 2000, ""), nil)
	if got.Code != 200 || contextHeaders(got) != "64k/65536/retry-grow" || r.runningKey() != other.Key {
		t.Fatalf("headers=%s log=%v", contextHeaders(got), r.log())
	}
	exit := s.inference.snapshot(gateSnapshot{}).Recent[0]
	if exit.Tier != "64k" || exit.Variant != "second" || *exit.ContextTokens != 65536 {
		t.Fatalf("retry attributed to %v", exit)
	}
}

func TestPreloadAndRequestedTierVerdictsAreIndependent(t *testing.T) {
	m := alternativeModel()
	m.Tiers[1].PeakRAMGiB = floatPointer(19)
	m.Tiers[2].PeakRAMGiB = floatPointer(10)
	cfg := DefaultConfig()
	cfg.Models = []Model{m}
	s := &Server{cfg: cfg}
	sample := admissionSample{memory: memorySnapshot{CommitGiB: 50, PhysicalGiB: 18}, gpu: adapter(2000)}
	status := s.statusChoice(m, sample).capacity
	if status.Tier != "32k" || status.Variant != "fast" || len(status.TierReasons) != 3 ||
		status.TierReasons["32k"] != "available" || status.TierReasons["64k"] != "insufficient_physical_memory" || status.TierReasons["128k"] != "available" {
		t.Fatalf("unexpected cold verdict: %+v", status)
	}
	sample.running = map[string]string{m.ID: "running"}
	sample.tiers = map[string]string{m.ID: "128k"}
	sample.memory = memorySnapshot{}
	status = s.statusChoice(m, sample).capacity
	if status.Tier != "128k" || status.TierReasons["64k"] != "available" || status.TierReasons["32k"] != "available" {
		t.Fatalf("larger loaded tier can serve smaller requests: %+v", status)
	}
	s.cfg.ContextAuto = false
	if c := s.statusChoice(m, sample); c.capacity.TierReasons != nil {
		t.Fatal("auto off advertised tier choices")
	}
}

// Exercise actual canary keys end-to-end with a fake router and fixed memory.
// Clear the artifact reference so this test never touches local model files.
func TestReferencePlacementsServePublicRequests(t *testing.T) {
	for _, id := range []string{"gptoss-20b-mxfp4-128k", "qwen4-35b-a3b-iq1m-512k", "qwen4-35b-a3b-iq3xxs-512k"} {
		t.Run(id, func(t *testing.T) {
			model := repoModel(t, id)
			model.ArtifactPath = ""
			if len(model.Tiers) < 2 || model.Tiers[0].Name != "32k" || len(model.Tiers[0].Variants) == 0 || model.VariantVRAMGiB == nil || *model.VariantVRAMGiB != 12.25 {
				t.Fatalf("missing reference tier or runtime limit for %s", id)
			}
			for _, larger := range model.Tiers[1:] {
				if len(larger.Variants) > 0 || larger.Profile.DraftNMax != nil || model.viewOf(larger).Runtime.ID != "amd-rocm-b13042-mix" {
					t.Fatalf("short-window tuning leaked into %s", larger.Key)
				}
			}
			router := newFakeRouter(t, model)
			srv, _ := newTierServer(t, router, nil, model)
			srv.memoryStatus = fixedMemory(40, 22)
			srv.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(2400), nil }
			cold := srv.admissionReading(routerSnapshot{}, true)
			projected := srv.statusChoice(model, cold)
			wantBuild := "amd-rocm-b13042-mix"
			if strings.HasPrefix(id, "qwen4-") {
				wantBuild = "amd-rocm-b13171-mix"
			}
			if projected.view.Runtime.ID != wantBuild {
				t.Fatalf("cold runtime %q, expected %q", projected.view.Runtime.ID, wantBuild)
			}
			key := projected.tier.Key
			if !projected.capacity.Available || projected.capacity.TierReasons["32k"] != "available" || projected.tier.Name != "32k" || projected.tier.Variant == "" {
				t.Fatalf("unexpected cold choice: %+v", projected.capacity)
			}
			// An externally supplied model name may never directly select a private key.
			path := "/v1/chat/completions"
			if response := post(t, srv, path, promptBody(key, 128, ""), nil); response.Code < 400 || len(router.log()) != 0 {
				t.Fatalf("private model selected: %d %v", response.Code, router.log())
			}
			response := post(t, srv, path, promptBody(id, 4096, ""), nil)
			if response.Code != 200 || contextHeaders(response) != "32k/32768/cold" || router.runningKey() != key {
				t.Fatalf("cold request: %d %s %v %s", response.Code, contextHeaders(response), router.log(), response.Body.String())
			}
			// Changing the observations between turns must not discard a usable prefix.
			srv.memoryStatus = fixedMemory(1, 1)
			srv.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(16000), nil }
			response = post(t, srv, path, promptBody(id, 2048, ""), map[string]string{"X-CIA-Context": "32k"})
			if response.Code != 200 || contextHeaders(response) != "32k/32768/none" || router.runningKey() != key {
				t.Fatalf("hot reuse: %d %v", response.Code, router.log())
			}
			for _, v := range model.Tiers[0].Variants {
				if v.Experimental || !v.Measured || v.Tokens != 32768 || v.Profile == nil || v.Profile.CacheTypeK != model.Tiers[0].Profile.CacheTypeK || v.Profile.CacheTypeV != model.Tiers[0].Profile.CacheTypeV {
					t.Fatalf("invalid base inheritance: %+v", v)
				}
				t.Run(v.Variant, func(t *testing.T) {
					checkReferencePlacement(t, model, v)
				})
				id2, slot, known := routerKeyOf([]Model{model}, v.Key)
				roundtrip, ok := model.tierBySlot(slot)
				if !known || id2 != id || !ok || roundtrip.Key != v.Key {
					t.Fatalf("unrecoverable router key %s", v.Key)
				}
				if _, bad := model.tierByName(slot); bad {
					t.Fatalf("private slot %q selectable by tier name", slot)
				}
			}
		})
	}
}

// A placement covered on every resource axis by an earlier one can never
// launch. Exercise the cold branch at each placement's own resource limits
// and check the exact process across a turn and an administrative unload.
func checkReferencePlacement(t *testing.T, model Model, v Tier) {
	t.Helper()
	r := newFakeRouter(t, model)
	s, _ := newTierServer(t, r, nil, model)
	view := model.viewOf(v)
	commit, ok := requiredCommitGiB(view)
	if !ok || view.UsableVRAMGiB == nil || view.PeakVRAMGiB == nil || view.PeakRAMGiB == nil {
		t.Fatal("missing resource limit")
	}
	desktop := (*view.UsableVRAMGiB - *view.PeakVRAMGiB) * 1024
	s.memoryStatus = fixedMemory(commit, *view.PeakRAMGiB+physicalReserveGiB)
	s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(desktop), nil }
	size := 4096
	if v.PreferFor != nil {
		size = 36000
	}
	for i, input := range []int{size, 2048} {
		res := post(t, s, "/v1/chat/completions", promptBody(model.ID, input, ""), nil)
		if res.Code != http.StatusOK || r.runningKey() != v.Key {
			t.Fatalf("turn %d at %.2f MiB, wanted %s, got %d %s", i+1, desktop, v.Key, res.Code, r.runningKey())
		}
		if got := s.inference.snapshot(gateSnapshot{}).Recent[0].RuntimeID; got != view.Runtime.ID {
			t.Fatalf("turn %d on %s: runtime %q, expected %q", i+1, v.Key, got, view.Runtime.ID)
		}
		if i == 1 && contextHeaders(res) != "32k/32768/none" {
			t.Fatalf("hot turn reloaded: %s", contextHeaders(res))
		}
	}
	if _, err := s.performModelControl(t.Context(), model.ID, "unload"); err != nil {
		t.Fatal(err)
	}
	log := r.log()
	if r.runningKey() != "" || len(log) == 0 || log[len(log)-1] != "unload:"+v.Key {
		t.Fatalf("unload missed %s: %v", v.Key, log)
	}
}

func TestReferenceLongInputRespectsCallerBudget(t *testing.T) {
	const id = "qwen4-35b-a3b-iq1m-512k"
	const path = "/v1/chat/completions"
	m := repoModel(t, id)
	m.ArtifactPath = ""
	for _, tc := range []struct {
		name  string
		size  int
		limit string
		read  bool
	}{
		{"short chat", 4096, `"max_tokens":100,`, false},
		{"short output", 30000, `"max_tokens":100,`, true},
		{"completion limit", 36000, `"max_completion_tokens":256,`, true},
		{"longer output", 36000, `"max_tokens":512,`, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			r := newFakeRouter(t, m)
			s, _ := newTierServer(t, r, nil, m)
			s.memoryStatus = fixedMemory(40, 22)
			s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(2400), nil }
			before := s.statusChoice(m, s.admissionReading(routerSnapshot{}, true)).tier
			if before.Name != "32k" || before.Variant == "" || before.PreferFor != nil {
				t.Fatalf("unexpected preload %+v", before)
			}
			req := strings.Replace(promptBody(id, tc.size, ""), `"max_tokens":100,`, tc.limit, 1)
			res := post(t, s, path, req, nil)
			key := r.runningKey()
			if res.Code != 200 || contextHeaders(res) != "32k/32768/cold" || (key != before.Key) != tc.read {
				t.Fatalf("unexpected cold choice %d %s %v (%s)", res.Code, contextHeaders(res), r.log(), before.Key)
			}
			_, slot, ok := routerKeyOf([]Model{m}, key)
			active, found := m.tierBySlot(slot)
			if !ok || !found || (active.PreferFor != nil) != tc.read {
				t.Fatalf("unexpected process %s", key)
			}
			if tc.read {
				// Keep the already paid input cost on a longer follow-up.
				req = strings.Replace(promptBody(id, 4096, ""), `"max_tokens":100,`, `"max_tokens":768,`, 1)
				res = post(t, s, path, req, nil)
				if res.Code != 200 || r.runningKey() != key || contextHeaders(res) != "32k/32768/none" {
					t.Fatalf("lost hot context %d %s %v", res.Code, contextHeaders(res), r.log())
				}
			}
		})
	}
}

func TestColdInputPreferenceOnlyReordersEligibleProcesses(t *testing.T) {
	m := alternativeModel()
	v := m.Tiers[0].Variants
	v[1].PreferFor = &placementPreference{MinPromptTokens: 6144, MaxOutputTokens: 256}
	v[1].PeakVRAMGiB = floatPointer(12)
	if p := (contextPlan{reserve: 100, estimate: promptEstimate{Lo: 8000}}).orderVariants(v); p[0].Variant != "fast" {
		t.Fatal("no caller limit promoted a read split")
	}
	for _, tc := range []struct {
		lo, limit, images int
		expected          string
	}{
		{6144, 256, 0, "read"}, {6143, 256, 0, "fast"}, {6144, 257, 0, "fast"}, {6144, 256, 1, "fast"},
	} {
		p := contextPlan{reserve: tc.limit, outputCapped: true, images: tc.images, estimate: promptEstimate{Lo: tc.lo, Mid: 9000}}
		if got := p.orderVariants(v); got[0].Variant != tc.expected || len(got) != 2 || v[0].Variant != "fast" {
			t.Fatalf("plan %+v got %s", tc, got[0].Variant)
		}
	}
	for _, tc := range []struct {
		name          string
		desktop       float64
		hot, expected string
	}{
		{"new short answer", 800, "", "read"},
		{"read split too large", 1800, "", "fast"},
		{"preserve prefix", 800, "fast", "fast"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			r := newFakeRouter(t, m)
			s, _ := newTierServer(t, r, nil, m)
			s.gpuMemory = func() (gpuMemorySnapshot, error) { return adapter(tc.desktop), nil }
			if tc.hot != "" {
				r.setRunning(m.ID + "--32k--" + tc.hot)
			}
			got := post(t, s, "/v1/chat/completions", promptBody(m.ID, 30000, ""), nil)
			if got.Code != 200 || r.runningKey() != m.ID+"--32k--"+tc.expected {
				t.Fatalf("unexpected route %d, log=%v", got.Code, r.log())
			}
			var body struct {
				Limit int `json:"max_tokens"`
			}
			if err := json.Unmarshal(r.chatBodies()[0], &body); err != nil || body.Limit != 100 {
				t.Fatal("output limit changed")
			}
			if tc.hot != "" && len(r.log()) != 1 {
				t.Fatalf("unexpected reload %v", r.log())
			}
			if v[0].Variant != "fast" {
				t.Fatal("modified manifest order")
			}
		})
	}
}
