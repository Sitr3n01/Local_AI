package edge

import (
	"bytes"
	"encoding/json"
	"math/rand"
	"net/http"
	"net/http/httptest"
	"os"
	"reflect"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
)

var (
	repoModelsOnce sync.Once
	repoModels     map[string]Model
	repoModelsErr  error
)

// retiredFixtures are the models retired on 2026-12-04 whose entries stay in
// the manifest. Their cards are still the only ones that exercise translations
// no deployed model needs today: Qwen 3.8 carries effort through
// chat_template_kwargs and Qwen 3.6 as a reasoning budget. repoModel brings them
// back as canary candidates, so these tests keep running on the repository's
// own data rather than on a hand-written copy.
var retiredFixtures = map[string]bool{
	"qwen38-27b-agent-128k":            true,
	"qwen38-27b-deep-32k":              true,
	"qwen36-35b-a3b-huge-256k":         true,
	"qwen38-27b-hauhaucs-agent-128k":   true,
	"qwen38-27b-swift15-iq3s-128k":     true,
	"qwen38-27b-byteshape-iq3s-128k":   true,
	"gemma4-26b-a4b-agentic-iq3m-128k": true,
	"gemma4-12b-coding-monkey-q4km":    true,
}

// loadRepoModels loads the repository manifest for canary with the retired
// fixtures revived.
func loadRepoModels() (map[string]Model, error) {
	data, err := os.ReadFile("../../config/models.yaml")
	if err != nil {
		return nil, err
	}
	var manifest map[string]any
	if err := json.Unmarshal(data, &manifest); err != nil {
		return nil, err
	}
	entries, _ := manifest["models"].([]any)
	for _, raw := range entries {
		entry, _ := raw.(map[string]any)
		if id, _ := entry["id"].(string); retiredFixtures[id] && entry["state"] == "retired" {
			entry["state"] = "candidate"
			entry["deployments"] = []any{"canary"}
		}
	}
	revived, err := json.Marshal(manifest)
	if err != nil {
		return nil, err
	}
	file, err := os.CreateTemp("", "models-revived-*.yaml")
	if err != nil {
		return nil, err
	}
	defer os.Remove(file.Name())
	if _, err := file.Write(revived); err != nil {
		file.Close()
		return nil, err
	}
	if err := file.Close(); err != nil {
		return nil, err
	}
	models, _, err := LoadModels(file.Name(), "canary")
	if err != nil {
		return nil, err
	}
	byID := make(map[string]Model, len(models))
	for _, model := range models {
		byID[model.ID] = model
	}
	return byID, nil
}

// repoModel returns a model of the repository manifest, so the shaping tests
// run on the data that is actually deployed and a manifest edit that breaks a
// translation fails here. Retired fixtures are found too (retiredFixtures).
func repoModel(t *testing.T, id string) Model {
	t.Helper()
	repoModelsOnce.Do(func() {
		repoModels, repoModelsErr = loadRepoModels()
	})
	if repoModelsErr != nil {
		t.Fatal(repoModelsErr)
	}
	model, ok := repoModels[id]
	if !ok {
		t.Fatalf("repository manifest has no model %q", id)
	}
	return model
}

func sameJSON(t *testing.T, got []byte, want string) {
	t.Helper()
	var a, b any
	if err := json.Unmarshal(got, &a); err != nil {
		t.Fatalf("shaped body is not JSON: %v\n%s", err, got)
	}
	if err := json.Unmarshal([]byte(want), &b); err != nil {
		t.Fatalf("expectation is not JSON: %v", err)
	}
	if !reflect.DeepEqual(a, b) {
		gotText, _ := json.MarshalIndent(a, "", " ")
		wantText, _ := json.MarshalIndent(b, "", " ")
		t.Fatalf("body mismatch\n got: %s\nwant: %s", gotText, wantText)
	}
}

const (
	qwen38 = "qwen38-27b-agent-128k"
	qwen36 = "qwen36-35b-a3b-huge-256k"
	gemma  = "gemma4-12b-qat-ud-q4xl-256k"
	gptoss = "gptoss-20b-mxfp4-128k"
)

func TestParseSamplingHeader(t *testing.T) {
	cases := []struct {
		name        string
		header      string
		want        samplingRequest
		wantDropped int
	}{
		{name: "empty", header: ""},
		{name: "no version means the whole line is ignored", header: "mode=agent, temperature=0.5"},
		{name: "wrong version", header: "v=2, temperature=0.5"},
		{name: "version only", header: "v=1", want: samplingRequest{Present: true, Apply: applyFill, Fields: map[string]float64{}}},
		{
			name:   "the contract's example",
			header: "v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20",
			want: samplingRequest{
				Present: true, Mode: "agent", Apply: applyOverride, ApplyExplicit: true, Effort: "medium",
				Fields: map[string]float64{"temperature": 0.6, "top_k": 20},
			},
		},
		{
			name:   "spaces, case and unknown keys",
			header: "  V=1 ,Mode= Chat ,future_key=zzz, thinking=OFF,max_tokens=4096 , apply=none",
			want: samplingRequest{
				Present: true, Mode: "chat", Apply: applyNone, ApplyExplicit: true, Thinking: "off", MaxTokens: 4096,
				Fields: map[string]float64{},
			},
		},
		{
			name:   "out of range values are dropped and counted",
			header: "v=1, temperature=2.5, top_p=0, top_k=201, min_p=-0.1, presence_penalty=2.1, repeat_penalty=0.4",
			want:   samplingRequest{Present: true, Apply: applyFill, Fields: map[string]float64{}}, wantDropped: 6,
		},
		{
			name:   "boundaries are inside",
			header: "v=1, temperature=0, top_p=1, top_k=0, min_p=1, presence_penalty=-2, repeat_penalty=2",
			want: samplingRequest{Present: true, Apply: applyFill, Fields: map[string]float64{
				"temperature": 0, "top_p": 1, "top_k": 0, "min_p": 1, "presence_penalty": -2, "repeat_penalty": 2,
			}},
		},
		{
			name:   "malformed values are dropped",
			header: "v=1, temperature=NaN, top_p=inf, top_k=20.5, min_p=0x1p-2, mode=planner, apply=sometimes, thinking=maybe, effort=extreme, max_tokens=0",
			want:   samplingRequest{Present: true, Apply: applyFill, Fields: map[string]float64{}}, wantDropped: 9,
		},
		{
			name:   "the first of a repeated key wins",
			header: "v=1, temperature=0.1, temperature=0.9",
			want:   samplingRequest{Present: true, Apply: applyFill, Fields: map[string]float64{"temperature": 0.1}},
		},
		{name: "a line longer than 512 bytes is ignored whole", header: "v=1, temperature=0.5," + strings.Repeat(" ", 512)},
	}
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			got, dropped := parseSamplingHeader(test.header)
			if !reflect.DeepEqual(got, test.want) {
				t.Fatalf("parsed = %+v, want %+v", got, test.want)
			}
			if dropped != test.wantDropped {
				t.Fatalf("dropped = %d, want %d", dropped, test.wantDropped)
			}
		})
	}
}

// The parser sees whatever a client types. It must never panic, never accept a
// value outside the contract's ranges, and ignore a line it was not meant to
// read.
func FuzzParseSamplingHeader(f *testing.F) {
	for _, seed := range []string{
		"", "v=1", "v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20",
		"v=1,,,=,==,temperature=", "v=1, temperature=1e999", "v=1, temperature=--1", "v=1, top_k=1e2",
		"v=1, max_tokens=99999999999999999999", "\x00v=1", "v=1, temperature=0x10", "v=1, thinking=on, effort=max",
		strings.Repeat("v=1,", 200),
	} {
		f.Add(seed)
	}
	f.Fuzz(func(t *testing.T, header string) {
		request, dropped := parseSamplingHeader(header)
		if dropped < 0 {
			t.Fatalf("negative drop count %d", dropped)
		}
		if len(header) > maxSamplingHeaderBytes && (request.Present || dropped != 0) {
			t.Fatalf("a %d-byte line was honoured", len(header))
		}
		if !request.Present && (len(request.Fields) != 0 || request.Mode != "" || request.Thinking != "" || request.Effort != "" || request.MaxTokens != 0) {
			t.Fatalf("an ignored line produced %+v", request)
		}
		for name, value := range request.Fields {
			if !fieldInRange(name, value) {
				t.Fatalf("%s=%v is outside the contract's range", name, value)
			}
		}
		if request.Present && !validApplyMode(request.Apply) {
			t.Fatalf("apply = %q", request.Apply)
		}
		if request.Mode != "" && !validMode(request.Mode) {
			t.Fatalf("mode = %q", request.Mode)
		}
		if request.MaxTokens < 0 {
			t.Fatalf("max_tokens = %d", request.MaxTokens)
		}
	})
}

// A bounded random sweep that runs on every `go test`, not only under -fuzz.
func TestParseSamplingHeaderSurvivesRandomInput(t *testing.T) {
	alphabet := []byte("v=1,; .-+eE0123456789abcxyz_:\x00\xff")
	generator := rand.New(rand.NewSource(42))
	for iteration := 0; iteration < 5000; iteration++ {
		raw := make([]byte, generator.Intn(160))
		for index := range raw {
			raw[index] = alphabet[generator.Intn(len(alphabet))]
		}
		if iteration%3 == 0 {
			raw = append([]byte("v=1,"), raw...)
		}
		request, _ := parseSamplingHeader(string(raw))
		for name, value := range request.Fields {
			if !fieldInRange(name, value) {
				t.Fatalf("%q produced %s=%v", raw, name, value)
			}
		}
	}
}

type shapeCase struct {
	name     string
	model    string
	route    string
	header   string
	modeHint string
	policy   string
	tools    bool
	intent   anthropicIntent
	reason   *bool // overrides the model's capabilities.reasoning
	body     string
	want     string
	applied  string
	dropped  int
	maxTok   int
}

func runShapeCases(t *testing.T, cases []shapeCase) {
	t.Helper()
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			model := repoModel(t, test.model)
			if test.reason != nil {
				model.Capabilities.Reasoning = *test.reason
			}
			header, dropped := parseSamplingHeader(test.header)
			result := shapeRequest(shapeInput{
				Route: test.route, Body: []byte(test.body), Model: model, Header: header,
				ModeHint: test.modeHint, Policy: test.policy, MaxOutput: model.maxOutputTokens(),
				HasTools: test.tools, Intent: test.intent,
			})
			sameJSON(t, result.Body, test.want)
			if result.Applied != test.applied {
				t.Errorf("applied =\n %s\nwant\n %s", result.Applied, test.applied)
			}
			if got := dropped + result.Dropped; got != test.dropped {
				t.Errorf("dropped = %d, want %d", got, test.dropped)
			}
			if test.maxTok != 0 && result.MaxTokens != test.maxTok {
				t.Errorf("effective max tokens = %d, want %d", result.MaxTokens, test.maxTok)
			}
		})
	}
}

func boolPtr(value bool) *bool { return &value }

const presetAll = "temperature+top_p+top_k+min_p+presence_penalty+repeat_penalty"

// Golden bodies for the precedence table, on the Qwen 3.8 card (thinking and
// effort travel through chat_template_kwargs).
func TestShapeChatCompletionsGolden(t *testing.T) {
	runShapeCases(t, []shapeCase{
		{
			name: "fill on an empty request takes the whole card", model: qwen38, route: routeChat,
			body: `{"model":"m","messages":[{"role":"user","content":"hi"}]}`,
			want: `{"model":"m","messages":[{"role":"user","content":"hi"}],
				"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"},"max_tokens":8192}`,
			applied: "mode=chat, set=thinking, header=-, body=-, preset=" + presetAll + "+thinking+effort+max_tokens",
			maxTok:  8192,
		},
		{
			name: "fill keeps what the client sent and never drops its kwargs", model: qwen38, route: routeChat,
			body: `{"model":"m","messages":[],"temperature":0.2,"max_tokens":1000,"chat_template_kwargs":{"preserve_thinking":true,"enable_thinking":false}}`,
			want: `{"model":"m","messages":[],"temperature":0.2,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,
				"max_tokens":1000,"chat_template_kwargs":{"preserve_thinking":true,"enable_thinking":false}}`,
			// thinking off in the body selects the card's non-thinking set, whose
			// values only fill what the client left out.
			applied: "mode=chat, set=instruct, header=-, body=temperature+thinking+max_tokens, preset=top_p+top_k+min_p+presence_penalty+repeat_penalty",
		},
		{
			name: "override puts the card ahead of the body and still keeps other kwargs", model: qwen38, route: routeChat,
			header: "v=1, apply=override",
			body:   `{"model":"m","messages":[],"temperature":0.2,"max_tokens":1000,"chat_template_kwargs":{"preserve_thinking":true,"enable_thinking":false}}`,
			want: `{"model":"m","messages":[],"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"max_tokens":1000,"chat_template_kwargs":{"preserve_thinking":true,"enable_thinking":true,"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=thinking, header=-, body=max_tokens, preset=" + presetAll + "+thinking+effort",
		},
		{
			name: "none sends exactly what the client sent", model: qwen38, route: routeChat,
			header: "v=1, apply=none",
			body:   `{"model":"m","messages":[],"temperature":0.2}`,
			want:   `{"model":"m","messages":[],"temperature":0.2}`, applied: "mode=chat, set=-, header=-, body=temperature, preset=-",
		},
		{
			name: "none still lets the header speak and still caps the output", model: qwen38, route: routeChat,
			header:  "v=1, apply=none, top_k=40, max_tokens=512, effort=medium",
			body:    `{"model":"m","messages":[],"max_tokens":99999}`,
			want:    `{"model":"m","messages":[],"top_k":40,"max_tokens":512,"chat_template_kwargs":{"reasoning_effort":"medium"}}`,
			applied: "mode=chat, set=-, header=top_k+effort+max_tokens, body=-, preset=-", maxTok: 512,
		},
		{
			name: "the contract's example header in agent mode", model: qwen38, route: routeChat,
			header: "v=1, mode=agent, apply=override, effort=medium, temperature=0.6, top_k=20",
			body:   `{"model":"m","messages":[],"tools":[{"type":"function","function":{"name":"x"}}]}`,
			want: `{"model":"m","messages":[],"tools":[{"type":"function","function":{"name":"x"}}],
				"temperature":0.6,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"medium"},"max_tokens":8192}`,
			applied: "mode=agent, set=thinking, header=temperature+top_k+effort, body=-, preset=top_p+min_p+presence_penalty+repeat_penalty+thinking+max_tokens",
		},
		{
			name: "thinking off in the header selects the non-thinking set and drops effort", model: qwen38, route: routeChat,
			header: "v=1, thinking=off",
			body:   `{"model":"m","messages":[],"reasoning_effort":"high"}`,
			want: `{"model":"m","messages":[],"reasoning_effort":"none",
				"temperature":0.7,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":false},"max_tokens":8192}`,
			applied: "mode=chat, set=instruct, header=thinking, body=-, preset=" + presetAll + "+max_tokens",
		},
		{
			name: "an effort the model does not express maps to the nearest one below", model: qwen38, route: routeChat,
			header: "v=1, effort=max",
			body:   `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"xhigh"}}`,
			applied: "mode=chat, set=thinking, header=effort, body=" + presetAll + "+max_tokens, preset=thinking",
		},
		{
			name: "a body effort in the OpenAI spelling is translated for the template", model: qwen38, route: routeChat,
			body: `{"model":"m","messages":[],"reasoning_effort":"high","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"reasoning_effort":"high","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"medium"}}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+effort+max_tokens, preset=thinking",
		},
		{
			name: "a template-native effort from the client wins under fill", model: qwen38, route: routeChat,
			body:    `{"model":"m","messages":[],"chat_template_kwargs":{"reasoning_effort":"xhigh"},"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want:    `{"model":"m","messages":[],"chat_template_kwargs":{"reasoning_effort":"xhigh","enable_thinking":true},"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+effort+max_tokens, preset=thinking",
		},
		{
			name: "max_tokens is the smallest of header, body and card, never above the card's ceiling", model: qwen38, route: routeChat,
			header: "v=1, max_tokens=300",
			body:   `{"model":"m","messages":[],"max_tokens":500}`,
			want: `{"model":"m","messages":[],"max_tokens":300,"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=thinking, header=max_tokens, body=-, preset=" + presetAll + "+thinking+effort", maxTok: 300,
		},
		{
			name: "a header max_tokens above the model's output ceiling is dropped", model: qwen38, route: routeChat,
			header: "v=1, apply=none, max_tokens=999999",
			body:   `{"model":"m","messages":[]}`,
			want:   `{"model":"m","messages":[]}`, applied: "mode=chat, set=-, header=-, body=-, preset=-", dropped: 1,
		},
		{
			name: "a body max_tokens above the ceiling is lowered even without a card", model: qwen38, route: routeChat,
			header: "v=1, apply=none",
			body:   `{"model":"m","messages":[],"max_completion_tokens":50000}`,
			want:   `{"model":"m","messages":[],"max_completion_tokens":8192}`, applied: "mode=chat, set=-, header=-, body=max_tokens, preset=-", maxTok: 8192,
		},
		{
			name: "out-of-range header values are dropped, not refused", model: qwen38, route: routeChat,
			header: "v=1, apply=override, temperature=9, top_p=0, top_k=999, min_p=3, presence_penalty=-9, repeat_penalty=0",
			body:   `{"model":"m","messages":[],"max_tokens":5}`,
			want: `{"model":"m","messages":[],"max_tokens":5,"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=thinking, header=-, body=max_tokens, preset=" + presetAll + "+thinking+effort", dropped: 6,
		},
		{
			name: "null fields in the body count as absent", model: qwen38, route: routeChat,
			body: `{"model":"m","messages":[],"temperature":null,"max_tokens":null,"chat_template_kwargs":null}`,
			want: `{"model":"m","messages":[],"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"},"max_tokens":8192}`,
			applied: "mode=chat, set=thinking, header=-, body=-, preset=" + presetAll + "+thinking+effort+max_tokens",
		},
		{
			name: "a chat_template_kwargs that is not an object is left alone", model: qwen38, route: routeChat,
			body:    `{"model":"m","messages":[],"chat_template_kwargs":"oops","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want:    `{"model":"m","messages":[],"chat_template_kwargs":"oops","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+max_tokens, preset=-",
		},
		{
			name: "a header that does not say v=1 is ignored whole", model: qwen38, route: routeChat,
			header: "mode=agent, apply=none, temperature=0.1",
			body:   `{"model":"m","messages":[],"temperature":0.2,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"temperature":0.2,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+max_tokens, preset=thinking+effort",
		},
		{
			name: "the per-client policy sets apply when the header does not", model: qwen38, route: routeChat,
			policy: applyOverride,
			body:   `{"model":"m","messages":[],"temperature":0.2,"max_tokens":5}`,
			want: `{"model":"m","messages":[],"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"max_tokens":5,"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=thinking, header=-, body=max_tokens, preset=" + presetAll + "+thinking+effort",
		},
		{
			name: "an explicit apply beats the per-client policy", model: qwen38, route: routeChat,
			policy: applyOverride, header: "v=1, apply=none",
			body: `{"model":"m","messages":[]}`,
			want: `{"model":"m","messages":[]}`, applied: "mode=chat, set=-, header=-, body=-, preset=-",
		},
	})
}

func TestShapeMode(t *testing.T) {
	body := `{"model":"m","messages":[]}`
	tools := `{"model":"m","messages":[],"tools":[{"type":"function","function":{"name":"x"}}]}`
	for _, test := range []struct {
		name, route, header, hint, body string
		hasTools                        bool
		want                            string
	}{
		{name: "no signal is chat", route: routeChat, body: body, want: modeChat},
		{name: "tools mean agent", route: routeChat, body: tools, want: modeAgent},
		{name: "an empty tool list is not tools", route: routeChat, body: `{"model":"m","messages":[],"tools":[]}`, want: modeChat},
		{name: "the Responses route means agent", route: routeResponses, body: `{"model":"m","input":"x"}`, want: modeAgent},
		{name: "X-CIA-Mode beats tools", route: routeChat, body: tools, hint: "chat", want: modeChat},
		{name: "the sampling header beats X-CIA-Mode", route: routeChat, body: body, header: "v=1, mode=agent", hint: "chat", want: modeAgent},
		{name: "an invalid X-CIA-Mode is ignored", route: routeChat, body: tools, hint: "planner", want: modeAgent},
		{name: "the Anthropic route reads the original request's tools", route: routeAnthropic, body: body, hasTools: true, want: modeAgent},
	} {
		t.Run(test.name, func(t *testing.T) {
			header, _ := parseSamplingHeader(test.header)
			result := shapeRequest(shapeInput{
				Route: test.route, Body: []byte(test.body), Model: repoModel(t, qwen38), Header: header,
				ModeHint: test.hint, HasTools: test.hasTools, MaxOutput: 8192,
			})
			if result.Mode != test.want {
				t.Fatalf("mode = %s, want %s", result.Mode, test.want)
			}
		})
	}
}

// Qwen 3.6 and Gemma 4 read no effort key: effort becomes a reasoning budget.
func TestShapeEffortAsReasoningBudget(t *testing.T) {
	runShapeCases(t, []shapeCase{
		{
			name: "the card's default effort becomes a budget", model: qwen36, route: routeChat,
			body: `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true},"reasoning_budget_tokens":6144}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+max_tokens, preset=thinking+effort",
		},
		{
			name: "the experimental level is not refused by the server", model: qwen36, route: routeChat,
			header: "v=1, apply=none, effort=max",
			body:   `{"model":"m","messages":[]}`,
			want:   `{"model":"m","messages":[],"reasoning_budget_tokens":24576}`, applied: "mode=chat, set=-, header=effort, body=-, preset=-",
		},
		{
			name: "a budget the client sent is left alone under fill", model: qwen36, route: routeChat,
			body: `{"model":"m","messages":[],"reasoning_budget_tokens":100,"reasoning_effort":"low","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"reasoning_budget_tokens":100,"reasoning_effort":"low","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true}}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+effort+max_tokens, preset=thinking",
		},
		{
			name: "Gemma maps medium to its budget", model: gemma, route: routeChat,
			header:  "v=1, apply=none, effort=medium, thinking=on",
			body:    `{"model":"m","messages":[]}`,
			want:    `{"model":"m","messages":[],"chat_template_kwargs":{"enable_thinking":true},"reasoning_budget_tokens":6144}`,
			applied: "mode=chat, set=-, header=thinking+effort, body=-, preset=-",
		},
		{
			name: "thinking off sets no budget", model: gemma, route: routeChat,
			header:  "v=1, effort=high, thinking=off",
			body:    `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"max_tokens":10}`,
			want:    `{"model":"m","messages":[],"temperature":0.5,"top_p":0.5,"top_k":5,"max_tokens":10,"chat_template_kwargs":{"enable_thinking":false}}`,
			applied: "mode=chat, set=default, header=thinking, body=temperature+top_p+top_k+max_tokens, preset=-",
		},
	})
}

// Qwen 4 reads its effort as a top-level reasoning_effort field: llama.cpp
// answers 500 when it travels only inside chat_template_kwargs. Thinking still
// travels through the template's enable_thinking key. The card is the
// repository's; reasoning is forced on so the cases do not depend on the
// manifest's capability flag.
func TestShapeEffortAsTopLevelField(t *testing.T) {
	const qwen4 = "qwen4-35b-a3b-iq3xxs-512k"
	on := boolPtr(true)
	thinkingSet := `"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1`
	instructSet := `"temperature":0.7,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1`
	runShapeCases(t, []shapeCase{
		{
			name: "fill puts the chat default at the top level, never in the kwargs", model: qwen4, route: routeChat, reason: on,
			body: `{"model":"m","messages":[]}`,
			want: `{"model":"m","messages":[],` + thinkingSet + `,
				"chat_template_kwargs":{"enable_thinking":true},"reasoning_effort":"low","max_tokens":16384}`,
			applied: "mode=chat, set=thinking, header=-, body=-, preset=" + presetAll + "+thinking+effort+max_tokens",
			maxTok:  16384,
		},
		{
			name: "agent mode takes the card's high", model: qwen4, route: routeChat, reason: on, tools: true,
			body: `{"model":"m","messages":[],"tools":[{"type":"function","function":{"name":"x"}}]}`,
			want: `{"model":"m","messages":[],"tools":[{"type":"function","function":{"name":"x"}}],` + thinkingSet + `,
				"chat_template_kwargs":{"enable_thinking":true},"reasoning_effort":"high","max_tokens":16384}`,
			applied: "mode=agent, set=thinking, header=-, body=-, preset=" + presetAll + "+thinking+effort+max_tokens",
		},
		{
			name: "a level the model does not express maps to the nearest one below", model: qwen4, route: routeChat, reason: on,
			header:  "v=1, apply=none, effort=medium",
			body:    `{"model":"m","messages":[]}`,
			want:    `{"model":"m","messages":[],"reasoning_effort":"low"}`,
			applied: "mode=chat, set=-, header=effort, body=-, preset=-",
		},
		{
			name: "the client's own level is kept where it already is", model: qwen4, route: routeChat, reason: on,
			body: `{"model":"m","messages":[],"reasoning_effort":"xhigh","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10}`,
			want: `{"model":"m","messages":[],"reasoning_effort":"xhigh","temperature":0.5,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,"max_tokens":10,
				"chat_template_kwargs":{"enable_thinking":true}}`,
			applied: "mode=chat, set=thinking, header=-, body=" + presetAll + "+effort+max_tokens, preset=thinking",
		},
		{
			name: "thinking off leaves no effort beside enable_thinking", model: qwen4, route: routeChat, reason: on,
			header: "v=1, thinking=off",
			body:   `{"model":"m","messages":[],"reasoning_effort":"high"}`,
			want: `{"model":"m","messages":[],` + instructSet + `,
				"chat_template_kwargs":{"enable_thinking":false},"max_tokens":16384}`,
			applied: "mode=chat, set=instruct, header=thinking, body=-, preset=" + presetAll + "+max_tokens",
		},
		{
			name: "the client's none turns thinking off the same way", model: qwen4, route: routeChat, reason: on,
			body: `{"model":"m","messages":[],"reasoning_effort":"none"}`,
			want: `{"model":"m","messages":[],` + instructSet + `,
				"chat_template_kwargs":{"enable_thinking":false},"max_tokens":16384}`,
			applied: "mode=chat, set=instruct, header=-, body=thinking, preset=" + presetAll + "+max_tokens",
		},
	})
}

func TestShapeResponsesRoute(t *testing.T) {
	runShapeCases(t, []shapeCase{
		{
			name: "Responses uses max_output_tokens and reasoning.effort, and the route means agent", model: qwen38, route: routeResponses,
			body: `{"model":"m","input":"hi","max_output_tokens":99999,"reasoning":{"effort":"high"},"temperature":0.4}`,
			want: `{"model":"m","input":"hi","max_output_tokens":8192,"reasoning":{"effort":"high"},"temperature":0.4,
				"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"medium"}}`,
			applied: "mode=agent, set=thinking, header=-, body=temperature+effort+max_tokens, preset=top_p+top_k+min_p+presence_penalty+repeat_penalty+thinking",
			maxTok:  8192,
		},
		{
			name: "override replaces the client's effort with the card's", model: qwen38, route: routeResponses,
			header: "v=1, apply=override",
			body:   `{"model":"m","input":"hi","reasoning":{"effort":"low"},"max_output_tokens":10}`,
			want: `{"model":"m","input":"hi","reasoning":{"effort":"low"},"max_output_tokens":10,
				"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"medium"}}`,
			applied: "mode=agent, set=thinking, header=-, body=max_tokens, preset=" + presetAll + "+thinking+effort",
		},
		{
			name: "reasoning.effort none means thinking off", model: qwen38, route: routeResponses,
			body: `{"model":"m","input":"hi","reasoning":{"effort":"none"},"max_output_tokens":10,"temperature":0.4,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1}`,
			want: `{"model":"m","input":"hi","reasoning":{"effort":"none"},"max_output_tokens":10,"temperature":0.4,"top_p":0.5,"top_k":5,"min_p":0.5,"presence_penalty":0.5,"repeat_penalty":1.1,
				"chat_template_kwargs":{"enable_thinking":false}}`,
			applied: "mode=agent, set=instruct, header=-, body=" + presetAll + "+thinking+max_tokens, preset=-",
		},
	})
}

func TestShapeAnthropicRoute(t *testing.T) {
	runShapeCases(t, []shapeCase{
		{
			name: "no thinking intent: the header's thinking=on does not turn reasoning on", model: qwen38, route: routeAnthropic,
			header:  "v=1, apply=override, thinking=on, effort=high",
			body:    `{"model":"m","max_tokens":5,"messages":[]}`,
			want:    `{"model":"m","max_tokens":5,"messages":[],"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1}`,
			applied: "mode=chat, set=thinking, header=-, body=max_tokens, preset=" + presetAll,
		},
		{
			name: "no thinking intent: the card does not turn it on either", model: qwen38, route: routeAnthropic,
			body:    `{"model":"m","max_tokens":5,"messages":[]}`,
			want:    `{"model":"m","max_tokens":5,"messages":[],"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1}`,
			applied: "mode=chat, set=thinking, header=-, body=max_tokens, preset=" + presetAll,
		},
		{
			name: "no thinking intent: an explicit off is honoured", model: qwen38, route: routeAnthropic,
			header: "v=1, thinking=off",
			body:   `{"model":"m","max_tokens":5,"messages":[]}`,
			want: `{"model":"m","max_tokens":5,"messages":[],"temperature":0.7,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":false}}`,
			applied: "mode=chat, set=instruct, header=thinking, body=max_tokens, preset=" + presetAll,
		},
		{
			name: "thinking enabled with an output_config effort is translated", model: qwen38, route: routeAnthropic, tools: true,
			intent: anthropicIntent{Present: true, Thinking: "on", Effort: "high"},
			body:   `{"model":"m","max_tokens":5,"messages":[],"tools":[{"type":"function","function":{"name":"x"}}]}`,
			want: `{"model":"m","max_tokens":5,"messages":[],"tools":[{"type":"function","function":{"name":"x"}}],
				"temperature":1,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":true,"reasoning_effort":"medium"}}`,
			applied: "mode=agent, set=thinking, header=-, body=thinking+effort+max_tokens, preset=" + presetAll,
		},
		{
			name: "thinking disabled by the client turns it off", model: qwen38, route: routeAnthropic,
			intent: anthropicIntent{Present: true, Thinking: "off"},
			body:   `{"model":"m","max_tokens":5,"messages":[]}`,
			want: `{"model":"m","max_tokens":5,"messages":[],"temperature":0.7,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,
				"chat_template_kwargs":{"enable_thinking":false}}`,
			applied: "mode=chat, set=instruct, header=-, body=thinking+max_tokens, preset=" + presetAll,
		},
		{
			name: "the client's own temperature survives fill", model: qwen38, route: routeAnthropic,
			body:    `{"model":"m","max_tokens":5,"messages":[],"temperature":0.3}`,
			want:    `{"model":"m","max_tokens":5,"messages":[],"temperature":0.3,"top_p":0.95,"top_k":20,"min_p":0,"presence_penalty":0,"repeat_penalty":1}`,
			applied: "mode=chat, set=thinking, header=-, body=temperature+max_tokens, preset=top_p+top_k+min_p+presence_penalty+repeat_penalty",
		},
	})
}

// A model that is not qualified to reason can only be told not to, and the
// card never injects reasoning or effort into it.
func TestShapeCapabilityInterplay(t *testing.T) {
	off := boolPtr(false)
	runShapeCases(t, []shapeCase{
		{
			name: "the card injects no thinking or effort and uses the non-thinking set", model: qwen38, route: routeChat, reason: off,
			body:    `{"model":"m","messages":[]}`,
			want:    `{"model":"m","messages":[],"temperature":0.7,"top_p":0.8,"top_k":20,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,"max_tokens":8192}`,
			applied: "mode=chat, set=instruct, header=-, body=-, preset=" + presetAll + "+max_tokens",
		},
		{
			name: "header thinking=on and an effort are dropped", model: qwen38, route: routeChat, reason: off,
			header: "v=1, apply=none, thinking=on, effort=high",
			body:   `{"model":"m","messages":[]}`,
			want:   `{"model":"m","messages":[]}`, applied: "mode=chat, set=-, header=-, body=-, preset=-", dropped: 2,
		},
		{
			name: "header thinking=off turns it off and clears a body effort the model would refuse", model: qwen38, route: routeChat, reason: off,
			header:  "v=1, apply=none, thinking=off",
			body:    `{"model":"m","messages":[],"reasoning_effort":"high"}`,
			want:    `{"model":"m","messages":[],"reasoning_effort":"none","chat_template_kwargs":{"enable_thinking":false}}`,
			applied: "mode=chat, set=-, header=thinking, body=-, preset=-",
		},
		{
			name: "without the header a body effort is left for the capability check to refuse", model: qwen38, route: routeChat, reason: off,
			header: "v=1, apply=none",
			body:   `{"model":"m","messages":[],"reasoning_effort":"high"}`,
			want:   `{"model":"m","messages":[],"reasoning_effort":"high"}`, applied: "mode=chat, set=-, header=-, body=-, preset=-",
		},
		{
			name: "gpt-oss has no thinking switch: thinking=off changes nothing it could act on", model: gptoss, route: routeChat, reason: boolPtr(true),
			header: "v=1, apply=none, effort=high, thinking=off",
			body:   `{"model":"m","messages":[]}`,
			want:   `{"model":"m","messages":[]}`, applied: "mode=chat, set=-, header=-, body=-, preset=-",
		},
		{
			name: "gpt-oss effort goes through the template", model: gptoss, route: routeChat, reason: boolPtr(true),
			header: "v=1, apply=none, effort=high",
			body:   `{"model":"m","messages":[]}`,
			want:   `{"model":"m","messages":[],"chat_template_kwargs":{"reasoning_effort":"high"}}`, applied: "mode=chat, set=-, header=effort, body=-, preset=-",
		},
		{
			name: "gpt-oss card has temperature and top_p only", model: gptoss, route: routeChat, reason: boolPtr(true),
			body:    `{"model":"m","messages":[],"max_tokens":9}`,
			want:    `{"model":"m","messages":[],"max_tokens":9,"temperature":1,"top_p":1,"chat_template_kwargs":{"reasoning_effort":"low"}}`,
			applied: "mode=chat, set=default, header=-, body=max_tokens, preset=temperature+top_p+effort",
		},
	})
}

// The same request, as it reaches the server, with a bad card or a bad
// header in play: nothing here may become a 400 or reach a log.
func TestShapingThroughTheServer(t *testing.T) {
	var logged bytes.Buffer
	var received []byte
	backend := func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/running":
			_, _ = w.Write([]byte(`{"running":[]}`))
		default:
			received = readAll(t, r)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1}}`))
		}
	}
	upstream := httptest.NewServer(http.HandlerFunc(backend))
	t.Cleanup(upstream.Close)
	cfg := testConfig(upstream.URL)
	model := repoModel(t, qwen38)
	model.Tiers, model.State = nil, "candidate"
	model.Deployments = []string{"canary"}
	cfg.Models = []Model{model}
	cfg.PublicModelID = model.ID
	cfg.LogOutput = &logged
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	server.memoryStatus = fixedMemory(64, 64)
	server.gpuMemory = idleGPU

	secret := "temperature=1.2345678, top_k=77"
	request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions",
		strings.NewReader(`{"model":"`+model.ID+`","messages":[{"role":"user","content":"hi"}],"reasoning_effort":"high"}`))
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+testInferenceToken)
	request.Header.Set("Content-Type", "application/json")
	request.Header.Set(samplingHeaderName, "v=1, apply=override, "+secret+", effort=low")
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", recorder.Code, recorder.Body.String())
	}
	applied := recorder.Header().Get(samplingAppliedHeader)
	if !strings.Contains(applied, "header=temperature+top_k+effort") {
		t.Fatalf("applied header = %q", applied)
	}
	var forwarded map[string]any
	if err := json.Unmarshal(received, &forwarded); err != nil {
		t.Fatal(err)
	}
	if forwarded["temperature"] != 1.2345678 || forwarded["top_k"] != float64(77) {
		t.Fatalf("header values did not reach the runtime: %v", forwarded)
	}
	kwargs, _ := forwarded["chat_template_kwargs"].(map[string]any)
	if kwargs["reasoning_effort"] != "low" {
		t.Fatalf("effort was not translated: %v", forwarded)
	}
	// The values travelled to the runtime and nowhere else.
	events := controlRequest(t, server.ControlHandler(), http.MethodGet, "/api/v1/status", nil).Body.String()
	for name, text := range map[string]string{"log": logged.String(), "status": events, "response headers": strings.Join(headerValues(recorder.Header()), "\n")} {
		for _, leaked := range []string{"1.2345678", "top_k=77", "v=1, apply"} {
			if strings.Contains(text, leaked) {
				t.Errorf("%s contains the header value %q", name, leaked)
			}
		}
	}

	t.Run("a bad header never becomes an error", func(t *testing.T) {
		request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions",
			strings.NewReader(`{"model":"`+model.ID+`","messages":[{"role":"user","content":"hi"}]}`))
		request.Host = "127.0.0.1:8090"
		request.Header.Set("Authorization", "Bearer "+testInferenceToken)
		request.Header.Set(samplingHeaderName, "v=1, temperature=NaN, top_k=-4, effort=ultra, "+strings.Repeat("x=1,", 10))
		recorder := httptest.NewRecorder()
		server.DataHandler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusOK {
			t.Fatalf("status = %d: %s", recorder.Code, recorder.Body.String())
		}
		if server.metrics.samplingDropped.Load() < 3 {
			t.Fatalf("drops were not counted: %d", server.metrics.samplingDropped.Load())
		}
	})

	t.Run("thinking off lets a model that cannot reason take a body effort", func(t *testing.T) {
		weak := repoModel(t, qwen38)
		weak.Tiers = nil
		weak.Capabilities.Reasoning = false
		cfg := testConfig(upstream.URL)
		cfg.Models, cfg.PublicModelID = []Model{weak}, weak.ID
		server, err := New(cfg)
		if err != nil {
			t.Fatal(err)
		}
		server.memoryStatus = fixedMemory(64, 64)
		server.gpuMemory = idleGPU
		send := func(header string) *httptest.ResponseRecorder {
			request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions",
				strings.NewReader(`{"model":"`+weak.ID+`","messages":[],"reasoning_effort":"high"}`))
			request.Host = "127.0.0.1:8090"
			request.Header.Set("Authorization", "Bearer "+testInferenceToken)
			if header != "" {
				request.Header.Set(samplingHeaderName, header)
			}
			recorder := httptest.NewRecorder()
			server.DataHandler().ServeHTTP(recorder, request)
			return recorder
		}
		if recorder := send(""); recorder.Code != http.StatusBadRequest || !strings.Contains(recorder.Body.String(), "reasoning") {
			t.Fatalf("a body effort on a model that cannot reason must still be refused: %d %s", recorder.Code, recorder.Body.String())
		}
		if recorder := send("v=1, thinking=off"); recorder.Code != http.StatusOK {
			t.Fatalf("thinking=off should make the request acceptable: %d %s", recorder.Code, recorder.Body.String())
		}
	})
}

func headerValues(header http.Header) []string {
	var values []string
	for _, list := range header {
		values = append(values, list...)
	}
	return values
}

func readAll(t *testing.T, r *http.Request) []byte {
	t.Helper()
	var buffer bytes.Buffer
	if _, err := buffer.ReadFrom(r.Body); err != nil {
		t.Fatal(err)
	}
	return buffer.Bytes()
}

func TestSamplingPolicyEnvironment(t *testing.T) {
	t.Setenv("CIA_EDGE_SAMPLING_POLICY", "eigent:override, opencode=none")
	policy, err := envSamplingPolicy("CIA_EDGE_SAMPLING_POLICY")
	if err != nil || policy["eigent"] != applyOverride || policy["opencode"] != applyNone {
		t.Fatalf("policy = %v, %v", policy, err)
	}
	for _, bad := range []string{"eigent", "eigent:sometimes", "Bad Label:fill", ":fill"} {
		t.Setenv("CIA_EDGE_SAMPLING_POLICY", bad)
		if _, err := envSamplingPolicy("CIA_EDGE_SAMPLING_POLICY"); err == nil {
			t.Errorf("%q was accepted", bad)
		}
	}
}

// The /v1/messages route reads thinking and output_config, which the canonical
// request no longer carries, and applies them to the converted body.
func TestAnthropicRouteShapesTheConvertedBodyThroughTheServer(t *testing.T) {
	var received atomic.Pointer[[]byte]
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/running" {
			_, _ = w.Write([]byte(`{"running":[]}`))
			return
		}
		body := readAll(t, r)
		received.Store(&body)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"id":"x","choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1}}`))
	}))
	t.Cleanup(upstream.Close)
	model := repoModel(t, qwen38)
	model.Tiers = nil
	cfg := testConfig(upstream.URL)
	cfg.Models, cfg.PublicModelID = []Model{model}, model.ID
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	server.memoryStatus = fixedMemory(64, 64)
	server.gpuMemory = idleGPU
	send := func(extra, header string) map[string]any {
		t.Helper()
		headers := map[string]string{}
		if header != "" {
			headers[samplingHeaderName] = header
		}
		response := postMessages(t, server, `{"model":"`+model.ID+`","max_tokens":5000,`+extra+`"messages":[{"role":"user","content":"hi"}]}`, headers)
		if response.Code != http.StatusOK {
			t.Fatalf("%d %s", response.Code, response.Body.String())
		}
		var forwarded map[string]any
		if err := json.Unmarshal(*received.Load(), &forwarded); err != nil {
			t.Fatal(err)
		}
		return forwarded
	}
	kwargsOf := func(body map[string]any) map[string]any {
		kwargs, _ := body["chat_template_kwargs"].(map[string]any)
		return kwargs
	}

	intent := send(`"thinking":{"type":"enabled","budget_tokens":2000},"output_config":{"effort":"high"},`, "")
	if kwargs := kwargsOf(intent); kwargs["enable_thinking"] != true || kwargs["reasoning_effort"] != "medium" || intent["max_tokens"] != float64(5000) {
		t.Fatalf("a request with intent was not translated: %v", intent)
	}
	if intent["thinking"] != nil || intent["output_config"] != nil {
		t.Fatalf("the Anthropic-only fields were forwarded: %v", intent)
	}
	bare := send("", "v=1, apply=override, thinking=on, effort=xhigh")
	if kwargs := kwargsOf(bare); kwargs != nil {
		t.Fatalf("a request that asked for no reasoning had it turned on: %v", bare)
	}
	if bare["temperature"] != float64(1) || bare["top_k"] != float64(20) {
		t.Fatalf("the card's sampling was not applied: %v", bare)
	}
	disabled := send(`"thinking":{"type":"disabled"},`, "")
	if kwargs := kwargsOf(disabled); kwargs["enable_thinking"] != false || disabled["temperature"] != 0.7 {
		t.Fatalf("thinking disabled was not honoured: %v", disabled)
	}
}

func TestConfigValidateRejectsABadSamplingPolicy(t *testing.T) {
	cfg := testConfig("http://127.0.0.1:19292")
	cfg.SamplingPolicy = map[string]string{"eigent": applyOverride}
	if err := cfg.Validate(); err != nil {
		t.Fatalf("a valid policy was rejected: %v", err)
	}
	for _, bad := range []map[string]string{{"eigent": "sometimes"}, {"Not A Label": applyFill}, {"": applyNone}} {
		cfg.SamplingPolicy = bad
		if err := cfg.Validate(); err == nil {
			t.Errorf("policy %v was accepted", bad)
		}
	}
}
