package edge

import (
	"fmt"
	"strings"
	"testing"
)

// tierSpec describes a tier for the table tests: its window and whether it is
// experimental.
type tierSpec struct {
	tokens       int
	experimental bool
	measured     bool
}

// tieredTestModel builds a model with tiers named and keyed the way the
// manifest generator does. Resources grow with the window so admission
// arithmetic has something to work with; every tier is statically admissible.
func tieredTestModel(id string, specs ...tierSpec) Model {
	maxOutput := 8192
	model := Model{
		ID: id, Object: "model", OwnedBy: "local", State: "candidate", Deployments: []string{"canary"},
		Capabilities: Capabilities{ChatCompletions: true, Streaming: true, Responses: true, FunctionCalling: true},
	}
	model.Profile.MaxOutputTokens = &maxOutput
	largest := 0
	for _, spec := range specs {
		name := tierNameFor(spec.tokens)
		commit := 6.0 + float64(spec.tokens)/65536
		vram := 5.0 + float64(spec.tokens)/65536
		tier := Tier{
			Name: name, Key: id + "--" + name, Tokens: spec.tokens, MaxOutputTokens: maxOutput,
			CompactThreshold: spec.tokens - 2*maxOutput, Experimental: spec.experimental, Measured: spec.measured,
			PeakCommitGiB: &commit, PeakVRAMGiB: &vram,
		}
		model.Tiers = append(model.Tiers, tier)
		if !spec.experimental && spec.tokens > largest {
			largest = spec.tokens
			model.ContextTokens = &spec.tokens
			model.PeakCommitGiB, model.PeakVRAMGiB = &commit, &vram
		}
	}
	return model
}

func (m Model) tierNamed(t *testing.T, name string) Tier {
	t.Helper()
	tier, ok := m.tierByName(name)
	if !ok {
		t.Fatalf("model %s has no tier %q", m.ID, name)
	}
	return tier
}

var (
	k32   = tierSpec{tokens: 32768}
	k64   = tierSpec{tokens: 65536}
	k128  = tierSpec{tokens: 131072}
	k1024 = tierSpec{tokens: 1048576, experimental: true}
)

func TestTierNamesFollowTheContract(t *testing.T) {
	for tokens, want := range map[int]string{32768: "32k", 65536: "64k", 131072: "128k", 262144: "256k", 1048576: "1024k", 0: "", -5: ""} {
		if got := tierNameFor(tokens); got != want {
			t.Errorf("tierNameFor(%d) = %q, want %q", tokens, got, want)
		}
	}
}

func TestContextHeaderParsing(t *testing.T) {
	model := tieredTestModel("m", k32, k64, k128, k1024)
	for _, test := range []struct {
		header  string
		manual  bool
		tier    string
		unknown bool
	}{
		{header: ""},
		{header: "auto"},
		{header: "  AUTO "},
		{header: "32k", manual: true, tier: "32k"},
		{header: "128K", manual: true, tier: "128k"},
		{header: "1024k", manual: true, tier: "1024k"},
		{header: "512k", unknown: true},
		{header: "2048k", unknown: true},
		{header: "1m", unknown: true},
		{header: "banana", unknown: true},
		{header: "32768", unknown: true},
		{header: "0123456789abcdef0123", unknown: true},
	} {
		got := parseContextRequest(test.header, model)
		if got.Manual != test.manual || got.Unknown != test.unknown || (test.manual && got.Tier.Name != test.tier) {
			t.Errorf("parseContextRequest(%q) = %+v, want manual=%v tier=%q unknown=%v", test.header, got, test.manual, test.tier, test.unknown)
		}
	}
}

func TestPromptEstimateSeedClampAndBoundaries(t *testing.T) {
	estimator := newRatioEstimator()
	if got := estimator.ratio("m"); got != 3.0 {
		t.Fatalf("seed ratio = %v, want 3.0", got)
	}
	if got := estimator.estimate("m", 30000); got.Mid != 10000 || got.Lo != 7000 || got.Hi != 13000 {
		t.Fatalf("estimate of 30000 bytes at the seed = %+v", got)
	}
	if got := estimator.estimate("m", 0); got != (promptEstimate{}) {
		t.Fatalf("an empty body estimates %+v", got)
	}
	// The clamp is 2..5 whatever the runtime reports.
	for _, test := range []struct {
		name          string
		bytes, tokens int
		want          float64
	}{
		{"observed below the floor", 1000, 1000, 3 + 0.3*(2-3)},
		{"observed above the ceiling", 100000, 1000, 3 + 0.3*(5-3)},
		{"observed in range", 4000, 1000, 3 + 0.3*(4-3)},
	} {
		fresh := newRatioEstimator()
		fresh.learn("m", test.bytes, test.tokens)
		if got := fresh.ratio("m"); got < test.want-1e-9 || got > test.want+1e-9 {
			t.Errorf("%s: ratio = %v, want %v", test.name, got, test.want)
		}
	}
	// Garbage observations change nothing, and a model never leaves the clamp.
	estimator.learn("m", 0, 100)
	estimator.learn("m", 100, 0)
	estimator.learn("m", -1, -1)
	if got := estimator.ratio("m"); got != 3.0 {
		t.Fatalf("ignored observations moved the ratio to %v", got)
	}
	for i := 0; i < 200; i++ {
		estimator.learn("m", 1_000_000, 1)
	}
	if got := estimator.ratio("m"); got < maxBytesPerToken-1e-6 || got > maxBytesPerToken {
		t.Fatalf("ratio escaped the clamp: %v", got)
	}
	for i := 0; i < 200; i++ {
		estimator.learn("m", 1, 1_000_000)
	}
	if got := estimator.ratio("m"); got > minBytesPerToken+1e-6 || got < minBytesPerToken {
		t.Fatalf("ratio escaped the clamp: %v", got)
	}
	// Models learn independently.
	if got := estimator.ratio("other"); got != 3.0 {
		t.Fatalf("a second model inherited %v", got)
	}
	// The boundaries of the estimate follow the clamp.
	if got := estimateFromRatio(0.1, 1000); got.Mid != 500 {
		t.Fatalf("ratio below the floor estimated %+v", got)
	}
	if got := estimateFromRatio(99, 1000); got.Mid != 200 {
		t.Fatalf("ratio above the ceiling estimated %+v", got)
	}
}

// An image is priced as an image, not as the base64 that carries it.
func TestPromptShapeSetsImagesApart(t *testing.T) {
	photo := `"data:image/jpeg;base64,` + strings.Repeat("Q", 5000) + `"`
	object := `{"url":` + photo + `}`
	for _, test := range []struct {
		name       string
		body       string
		images     int
		imageBytes int
	}{
		{"chat part", `{"messages":[{"role":"user","content":[{"type":"text","text":"oi"},{"type":"image_url","image_url":` + object + `}]}]}`, 1, len(object)},
		{"chat part with a bare URL", `{"messages":[{"role":"user","content":[{"type":"image_url","image_url":` + photo + `}]}]}`, 1, len(photo)},
		{"images across the history", `{"messages":[{"role":"user","content":[{"type":"image_url","image_url":` + object + `}]},{"role":"assistant","content":"um gato"},{"role":"user","content":[{"type":"image_url","image_url":` + object + `},{"type":"text","text":"e este?"}]}]}`, 2, 2 * len(object)},
		{"Responses part", `{"input":[{"role":"user","content":[{"type":"input_image","image_url":` + photo + `}]}]}`, 1, len(photo)},
		{"Responses item", `{"input":[{"type":"input_image","image_url":` + photo + `}]}`, 1, len(photo)},
		{"plain text", `{"messages":[{"role":"user","content":"oi"}]}`, 0, 0},
		{"Responses text", `{"input":"oi"}`, 0, 0},
		{"not JSON", `nope`, 0, 0},
	} {
		text, images := promptShape([]byte(test.body))
		if images != test.images || text != len(test.body)-test.imageBytes {
			t.Errorf("%s: %d bytes of text and %d images, want %d and %d", test.name, text, images, len(test.body)-test.imageBytes, test.images)
		}
	}
	if got := estimateFromRatio(3, 3000).plus(2 * imageTokenAllowance); got.Mid != 1000+2*imageTokenAllowance ||
		got.Lo != 700+2*imageTokenAllowance || got.Hi != 1300+2*imageTokenAllowance {
		t.Fatalf("two images on 3000 bytes of text estimated %+v", got)
	}
	if got := estimateFromRatio(3, 3000).plus(0); got != estimateFromRatio(3, 3000) {
		t.Fatalf("no images changed the estimate to %+v", got)
	}
}

func TestOutputReserve(t *testing.T) {
	for _, test := range []struct{ requested, tierMax, want int }{
		{requested: 100, tierMax: 8192, want: 100},
		{requested: 50000, tierMax: 8192, want: 8192},
		{requested: 0, tierMax: 8192, want: 8192},
		{requested: 0, tierMax: 0, want: defaultOutputReserve},
		{requested: 300, tierMax: 0, want: 300},
	} {
		if got := outputReserve(test.requested, test.tierMax); got != test.want {
			t.Errorf("outputReserve(%d, %d) = %d, want %d", test.requested, test.tierMax, got, test.want)
		}
	}
}

type selectCase struct {
	name        string
	tiers       []tierSpec
	auto        *bool
	manual      string
	loaded      string
	otherLoaded bool
	estimate    promptEstimate
	reserve     int

	wantTier      string
	wantEvent     string
	wantOverflow  bool
	wantFallbacks []string
}

func estimateOf(mid int) promptEstimate {
	return estimateFromRatio(3.0, mid*3)
}

func TestSelectTier(t *testing.T) {
	off := false
	cases := []selectCase{
		// Automatic, nothing loaded: the smallest tier holding (hi + reserve) with
		// 25% of room because a load is paid for anyway.
		{name: "cold, tiny prompt", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(500), reserve: 100, wantTier: "32k", wantEvent: eventCold},
		{name: "cold, fits only with the margin dropped", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(21000), reserve: 100, wantTier: "64k", wantEvent: eventCold},
		{name: "cold, just under the margin boundary", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(19000), reserve: 100, wantTier: "32k", wantEvent: eventCold, wantFallbacks: nil},
		{name: "cold, large prompt goes to the ceiling", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(80000), reserve: 8192, wantTier: "128k", wantEvent: eventCold, wantFallbacks: []string{"64k", "32k"}[:0]},
		{name: "cold, the reserve counts", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(15000), reserve: 8192, wantTier: "64k", wantEvent: eventCold},
		{name: "cold, another model is loaded", tiers: []tierSpec{k32, k64, k128}, otherLoaded: true, estimate: estimateOf(500), reserve: 100, wantTier: "32k", wantEvent: eventSwitch},

		// Automatic, loaded: sticky while it holds the low estimate plus the reserve.
		{name: "loaded tier holds the prompt", tiers: []tierSpec{k32, k64, k128}, loaded: "32k", estimate: estimateOf(5000), reserve: 100, wantTier: "32k", wantEvent: eventNone},
		{name: "sticky at the low estimate", tiers: []tierSpec{k32, k64, k128}, loaded: "32k", estimate: estimateOf(32000), reserve: 100, wantTier: "32k", wantEvent: eventNone},
		{name: "grows when even the low estimate does not fit", tiers: []tierSpec{k32, k64, k128}, loaded: "32k", estimate: estimateOf(47000), reserve: 100, wantTier: "64k", wantEvent: eventGrow},
		{name: "grows to the smallest tier holding the high estimate, without the cold margin", tiers: []tierSpec{k32, k64, k128}, loaded: "32k", estimate: estimateOf(48000), reserve: 100, wantTier: "64k", wantEvent: eventGrow},
		{name: "grows past a tier the high estimate overflows", tiers: []tierSpec{k32, k64, k128}, loaded: "32k", estimate: estimateOf(52000), reserve: 100, wantTier: "128k", wantEvent: eventGrow},
		{name: "never shrinks, however small the prompt", tiers: []tierSpec{k32, k64, k128}, loaded: "128k", estimate: estimateOf(10), reserve: 10, wantTier: "128k", wantEvent: eventNone},
		{name: "never shrinks from the middle either", tiers: []tierSpec{k32, k64, k128}, loaded: "64k", estimate: estimateOf(100), reserve: 100, wantTier: "64k", wantEvent: eventNone},

		// The ceiling and the overflow.
		{name: "prompt over the ceiling is an overflow", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(200000), reserve: 100, wantTier: "128k", wantEvent: eventCold, wantOverflow: true},
		{name: "the low estimate decides the overflow (exactly at the boundary)", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(175543), reserve: 8192, wantTier: "128k", wantEvent: eventCold},
		{name: "one token over the low-estimate boundary is an overflow", tiers: []tierSpec{k32, k64, k128}, estimate: estimateOf(175560), reserve: 8192, wantTier: "128k", wantEvent: eventCold, wantOverflow: true},
		{name: "a loaded tier below the need grows to the ceiling", tiers: []tierSpec{k32, k64, k128}, loaded: "64k", estimate: estimateOf(100000), reserve: 100, wantTier: "128k", wantEvent: eventGrow},

		// Manual: at least this tier.
		{name: "manual, nothing loaded, loads the named tier", tiers: []tierSpec{k32, k64, k128}, manual: "64k", estimate: estimateOf(500), reserve: 100, wantTier: "64k", wantEvent: eventCold},
		{name: "manual, a larger tier is loaded: used as it is", tiers: []tierSpec{k32, k64, k128}, manual: "32k", loaded: "128k", estimate: estimateOf(500), reserve: 100, wantTier: "128k", wantEvent: eventNone},
		{name: "manual, an equal tier is loaded", tiers: []tierSpec{k32, k64, k128}, manual: "64k", loaded: "64k", estimate: estimateOf(500), reserve: 100, wantTier: "64k", wantEvent: eventNone},
		{name: "manual, a smaller tier is loaded: loads the named one", tiers: []tierSpec{k32, k64, k128}, manual: "128k", loaded: "32k", estimate: estimateOf(500), reserve: 100, wantTier: "128k", wantEvent: eventGrow},
		{name: "manual, another model is loaded", tiers: []tierSpec{k32, k64, k128}, manual: "64k", otherLoaded: true, estimate: estimateOf(500), reserve: 100, wantTier: "64k", wantEvent: eventSwitch},
		{name: "manual never grows beyond what was named", tiers: []tierSpec{k32, k64, k128}, manual: "32k", estimate: estimateOf(60000), reserve: 100, wantTier: "32k", wantEvent: eventCold, wantOverflow: true},
		{name: "manual is not an overflow when a larger tier is already loaded", tiers: []tierSpec{k32, k64, k128}, manual: "32k", loaded: "128k", estimate: estimateOf(40000), reserve: 100, wantTier: "128k", wantEvent: eventNone},

		// Experimental tiers are reachable by name and by nothing else.
		{name: "auto never picks an experimental tier", tiers: []tierSpec{k32, k64, k1024}, estimate: estimateOf(100000), reserve: 100, wantTier: "64k", wantEvent: eventCold, wantOverflow: true},
		{name: "an experimental tier is not the ceiling", tiers: []tierSpec{k32, k1024}, estimate: estimateOf(500), reserve: 100, wantTier: "32k", wantEvent: eventCold},
		{name: "manual by name reaches the experimental tier", tiers: []tierSpec{k32, k64, k1024}, manual: "1024k", estimate: estimateOf(500), reserve: 100, wantTier: "1024k", wantEvent: eventCold},
		{name: "a loaded experimental tier is kept in auto", tiers: []tierSpec{k32, k64, k1024}, loaded: "1024k", estimate: estimateOf(100000), reserve: 100, wantTier: "1024k", wantEvent: eventNone},
		{name: "a loaded experimental tier is never shrunk for a small prompt", tiers: []tierSpec{k32, k64, k1024}, loaded: "1024k", estimate: estimateOf(100), reserve: 100, wantTier: "1024k", wantEvent: eventNone},

		// The kill switch always loads the ceiling, which is what loading was
		// before tiers existed.
		{name: "kill switch: ceiling when cold", tiers: []tierSpec{k32, k64, k128}, auto: &off, estimate: estimateOf(500), reserve: 100, wantTier: "128k", wantEvent: eventCold},
		{name: "kill switch: ceiling even when a smaller tier is loaded", tiers: []tierSpec{k32, k64, k128}, auto: &off, loaded: "32k", estimate: estimateOf(500), reserve: 100, wantTier: "128k", wantEvent: eventGrow},
		{name: "kill switch: ignores a manual request", tiers: []tierSpec{k32, k64, k128}, auto: &off, manual: "32k", estimate: estimateOf(500), reserve: 100, wantTier: "128k", wantEvent: eventCold},
		{name: "kill switch: never an overflow decision", tiers: []tierSpec{k32, k64, k128}, auto: &off, estimate: estimateOf(500000), reserve: 100, wantTier: "128k", wantEvent: eventCold},

		// A model without tiers has one window and nothing to choose.
		{name: "one implicit tier", tiers: nil, estimate: estimateOf(500), reserve: 100, wantTier: "64k", wantEvent: eventCold},
	}
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			model := tieredTestModel("m", test.tiers...)
			if test.tiers == nil {
				window := 65536
				model.ContextTokens = &window
			}
			input := selectionInput{
				Model: model, Auto: test.auto == nil || *test.auto, OtherLoaded: test.otherLoaded,
				Estimate: test.estimate, Reserve: test.reserve,
			}
			if test.manual != "" {
				input.Request = parseContextRequest(test.manual, model)
			}
			if test.loaded != "" {
				loaded := model.tierNamed(t, test.loaded)
				input.Loaded = &loaded
			}
			got := selectTier(input)
			if got.Tier.Name != test.wantTier || got.Event != test.wantEvent {
				t.Fatalf("selected %s/%s, want %s/%s", got.Tier.Name, got.Event, test.wantTier, test.wantEvent)
			}
			if (got.Overflow != nil) != test.wantOverflow {
				t.Fatalf("overflow = %+v, want %v", got.Overflow, test.wantOverflow)
			}
			if test.wantFallbacks != nil {
				var names []string
				for _, tier := range got.Fallbacks {
					names = append(names, tier.Name)
				}
				if fmt.Sprint(names) != fmt.Sprint(test.wantFallbacks) {
					t.Fatalf("fallbacks = %v, want %v", names, test.wantFallbacks)
				}
			}
		})
	}
}

func TestSelectTierFallbacksAreSmallerTiersThatStillFitTheHighEstimate(t *testing.T) {
	model := tieredTestModel("m", k32, k64, k128)
	got := selectTier(selectionInput{Model: model, Auto: true, Estimate: estimateOf(60000), Reserve: 100})
	if got.Tier.Name != "128k" {
		t.Fatalf("selected %s", got.Tier.Name)
	}
	// 64k holds the high estimate (78000 does not fit 65536), so only nothing
	// smaller qualifies; a prompt that would fit 64k lists it.
	if len(got.Fallbacks) != 0 {
		t.Fatalf("fallbacks = %+v", got.Fallbacks)
	}
	got = selectTier(selectionInput{Model: model, Auto: true, Estimate: estimateOf(30000), Reserve: 100})
	if got.Tier.Name != "64k" {
		t.Fatalf("selected %s", got.Tier.Name)
	}
	names := []string{}
	for _, tier := range got.Fallbacks {
		names = append(names, tier.Name)
	}
	if fmt.Sprint(names) != "[]" {
		// The high estimate (39000) plus the reserve does not fit 32k.
		t.Fatalf("fallbacks = %v", names)
	}
	got = selectTier(selectionInput{Model: model, Auto: true, Estimate: estimateOf(21000), Reserve: 100})
	if got.Tier.Name != "64k" || len(got.Fallbacks) != 1 || got.Fallbacks[0].Name != "32k" {
		// 26000+100 fits 32k, but the cold margin sized 64k.
		t.Fatalf("selected %s with fallbacks %+v", got.Tier.Name, got.Fallbacks)
	}
	// A loaded tier is a floor for the fallbacks too: they never shrink it.
	loaded := model.tierNamed(t, "64k")
	got = selectTier(selectionInput{Model: model, Auto: true, Loaded: &loaded, Estimate: estimateOf(95000), Reserve: 100})
	if got.Tier.Name != "128k" || len(got.Fallbacks) != 0 {
		t.Fatalf("selected %s with fallbacks %+v", got.Tier.Name, got.Fallbacks)
	}
}

func TestGrowAfterOverflow(t *testing.T) {
	model := tieredTestModel("m", k32, k64, k128, k1024)
	current := model.tierNamed(t, "32k")
	for _, test := range []struct {
		prompt, reserve int
		want            string
		ok              bool
	}{
		{prompt: 40000, reserve: 100, want: "64k", ok: true},
		{prompt: 65536 - 100, reserve: 100, want: "64k", ok: true},
		{prompt: 65536 - 99, reserve: 100, want: "128k", ok: true},
		{prompt: 131072 - 100, reserve: 100, want: "128k", ok: true},
		// Nothing automatic selection may reach holds it: the experimental tier
		// never counts.
		{prompt: 131072 - 99, reserve: 100, ok: false},
		{prompt: 500000, reserve: 100, ok: false},
	} {
		got, ok := growAfterOverflow(model, current, test.prompt, test.reserve)
		if ok != test.ok || (ok && got.Name != test.want) {
			t.Errorf("growAfterOverflow(prompt=%d) = %s,%v want %s,%v", test.prompt, got.Name, ok, test.want, test.ok)
		}
	}
	// It only ever grows.
	large := model.tierNamed(t, "128k")
	if got, ok := growAfterOverflow(model, large, 140000, 100); ok {
		t.Errorf("grew from the ceiling to %s", got.Name)
	}
}

func TestCeilingIsTheLargestNonExperimentalTierThatPassesStaticAdmission(t *testing.T) {
	model := tieredTestModel("m", k32, k64, k128, k1024)
	if got := model.ceilingTier(); got.Name != "128k" {
		t.Fatalf("ceiling = %s, want 128k", got.Name)
	}
	// The 128k tier needs a device budget it does not fit: the ceiling drops to
	// the largest one that does.
	budget := 9.0
	model.DeviceVRAMGiB = &budget
	if got := model.ceilingTier(); got.Name != "64k" {
		t.Fatalf("ceiling under a 9 GiB budget = %s, want 64k", got.Name)
	}
	budget = 1.0
	if got := model.ceilingTier(); got.Name != "32k" {
		t.Fatalf("when nothing fits the smallest stands in, got %s", got.Name)
	}
	// An experimental tier is never the ceiling, however large.
	only := tieredTestModel("x", k32, k1024)
	if got := only.ceilingTier(); got.Name != "32k" {
		t.Fatalf("ceiling = %s", got.Name)
	}
}

func TestUpstreamOverflowRecognition(t *testing.T) {
	for _, test := range []struct {
		name string
		body string
		want overflowInfo
		ok   bool
	}{
		{"llama-server's refusal", `{"error":{"code":400,"message":"request (70210 tokens) exceeds the available context size (65536 tokens), try increasing it","type":"exceed_context_size_error","n_prompt_tokens":70210,"n_ctx":65536}}`, overflowInfo{70210, 65536}, true},
		{"typed but without the counts", `{"error":{"type":"exceed_context_size_error"}}`, overflowInfo{}, true},
		{"counted but untyped", `{"error":{"n_prompt_tokens":5,"n_ctx":4}}`, overflowInfo{5, 4}, true},
		{"another 400", `{"error":{"code":400,"message":"bad","type":"invalid_request_error"}}`, overflowInfo{}, false},
		{"not JSON", `nope`, overflowInfo{}, false},
		{"absurd counts are discarded", `{"error":{"type":"exceed_context_size_error","n_prompt_tokens":1e30,"n_ctx":-4}}`, overflowInfo{}, true},
	} {
		got, ok := parseUpstreamOverflow([]byte(test.body))
		if ok != test.ok || got != test.want {
			t.Errorf("%s: got %+v,%v want %+v,%v", test.name, got, ok, test.want, test.ok)
		}
	}
}
