package edge

import (
	"bytes"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

// goldenFamilies are one model per family of the roster: the golden file is the
// `cia` block exactly as GET /v1/models serves it. They are generated from the
// repository manifest, so a manifest edit that changes what a client is told
// shows up as a diff here, to be read and committed on purpose
// (CIA_UPDATE_GOLDEN=1 rewrites them).
var goldenFamilies = []struct{ file, id string }{
	{"qwen38-heavy-kwargs", "qwen38-27b-agent-128k"},
	{"qwen38-single-tier", "qwen38-27b-deep-32k"},
	{"qwen36-light-budget", "qwen36-35b-a3b-huge-256k"},
	{"gemma4-light-experimental-512k", "gemma4-12b-qat-ud-q4xl-256k"},
	{"gptoss-reasoning-32k", "gptoss-20b-mxfp4-128k"},
	{"gemma4-coding-monkey-thinking-off", "gemma4-12b-coding-monkey-q4km"},
	{"gemma4-agentic-agent-only", "gemma4-26b-a4b-agentic-iq3m-128k"},
}

func goldenCIA(t *testing.T, model Model) []byte {
	t.Helper()
	block := buildCIA(model)
	if block == nil {
		t.Fatalf("%s has no cia block", model.ID)
	}
	encoded, err := json.MarshalIndent(block, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	return append(encoded, '\n')
}

func TestCIABlockGoldenPerModelFamily(t *testing.T) {
	for _, family := range goldenFamilies {
		t.Run(family.file, func(t *testing.T) {
			got := goldenCIA(t, repoModel(t, family.id))
			path := filepath.Join("..", "..", "testdata", "cia", family.file+".json")
			if os.Getenv("CIA_UPDATE_GOLDEN") == "1" {
				if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(path, got, 0o644); err != nil {
					t.Fatal(err)
				}
			}
			want, err := os.ReadFile(path)
			if err != nil {
				t.Fatalf("%v (CIA_UPDATE_GOLDEN=1 writes it)", err)
			}
			if !bytes.Equal(bytes.ReplaceAll(got, []byte("\r\n"), []byte("\n")), bytes.ReplaceAll(want, []byte("\r\n"), []byte("\n"))) {
				t.Fatalf("the cia block of %s changed:\n%s\nwant:\n%s", family.id, got, want)
			}
		})
	}
}

// The block served over HTTP is the same thing, nested under the model, and a
// client that sizes prompts by context_length gets the ceiling automatic
// selection will grow to, not the largest window.
func TestOpenAICatalogServesTheBlockAndTheCeiling(t *testing.T) {
	models := []Model{repoModel(t, "gemma4-12b-qat-ud-q4xl-256k"), repoModel(t, "qwen38-27b-deep-32k")}
	cfg := testConfig("http://127.0.0.1:1")
	cfg.Models, cfg.PublicModelID = models, models[0].ID
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	payload := getModels(t, server, testInferenceToken)
	byID := map[string]map[string]any{}
	for _, raw := range payload["data"].([]any) {
		entry := raw.(map[string]any)
		byID[entry["id"].(string)] = entry
	}
	gemma := byID["gemma4-12b-qat-ud-q4xl-256k"]
	if gemma["context_length"] != float64(262144) {
		t.Fatalf("context_length = %v, want the 256k ceiling and not the 1024k experimental tier", gemma["context_length"])
	}
	block := gemma["cia"].(map[string]any)
	if block["v"] != float64(1) || block["context"].(map[string]any)["auto_ceiling"] != "256k" {
		t.Fatalf("cia = %v", block)
	}
	if _, present := byID["qwen38-27b-deep-32k"]["cia"]; !present {
		t.Fatal("a model with one implicit tier still describes itself")
	}
	for _, internal := range []string{"Tiers", "tiers", "Shaping", "shaping", "router_key", "RouterKey", "Tier", "tier"} {
		if _, present := gemma[internal]; present {
			t.Errorf("internal field %q reached /v1/models", internal)
		}
	}
	// Re-encoding the served block gives exactly the golden one.
	served, _ := json.Marshal(block)
	var fromGolden any
	if err := json.Unmarshal(goldenCIA(t, models[0]), &fromGolden); err != nil {
		t.Fatal(err)
	}
	var fromServed any
	_ = json.Unmarshal(served, &fromServed)
	if !reflect.DeepEqual(fromGolden, fromServed) {
		t.Fatalf("the served block differs from the golden one:\n%s", served)
	}
}

// The Claude gateway catalog stays what it was apart from context_length,
// which is now the ceiling.
func TestClaudeCatalogIsUnchangedExceptForContextLength(t *testing.T) {
	models, _, err := LoadModels(filepath.Join("..", "..", "config", "models.yaml"), "canary")
	if err != nil {
		t.Fatal(err)
	}
	cfg := testConfig("http://127.0.0.1:1")
	cfg.Models = models
	cfg.PublicModelID = "gemma4-12b-qat-ud-q4xl-256k"
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	payload := getModels(t, server, testClaudeGatewayToken)
	allowed := map[string]bool{
		"id": true, "cia_real_model_id": true, "object": true, "owned_by": true, "display_name": true,
		"capabilities": true, "anthropic_family_tier": true, "max_input_tokens": true, "context_length": true,
	}
	byID := map[string]Model{}
	for _, model := range models {
		byID[model.ID] = model
	}
	seen := 0
	for _, raw := range payload["data"].([]any) {
		entry := raw.(map[string]any)
		for key := range entry {
			if !allowed[key] {
				t.Errorf("the Claude catalog gained field %q", key)
			}
		}
		model := byID[entry["cia_real_model_id"].(string)]
		if entry["id"] != claudeExternalModelID(model.ID) || entry["display_name"] != model.DisplayName || entry["anthropic_family_tier"] != claudeDesktopCompatibilityTier {
			t.Errorf("%s changed identity: %v", model.ID, entry)
		}
		if got := entry["max_input_tokens"]; got != float64(*model.ContextTokens) {
			t.Errorf("%s max_input_tokens = %v, want the model-level window %d", model.ID, got, *model.ContextTokens)
		}
		if got := entry["context_length"]; got != float64(*model.autoCeilingTokens()) {
			t.Errorf("%s context_length = %v, want the ceiling %d", model.ID, got, *model.autoCeilingTokens())
		}
		seen++
	}
	if seen != len(models) {
		t.Fatalf("catalog lists %d of %d models", seen, len(models))
	}
}

func TestStaticAdmissionDecidesWhatTheCatalogCallsAdmissible(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128, tierSpec{tokens: 1048576, experimental: true, measured: false})
	block := buildCIA(model)
	admissible := map[string]bool{}
	for _, tier := range block.Context.Tiers {
		admissible[tier.Name] = tier.Admissible
	}
	if !admissible["32k"] || !admissible["128k"] || admissible["1024k"] {
		t.Fatalf("admissible = %v: an experimental tier that was never measured is not admissible", admissible)
	}
	model.Tiers[3].Measured = true
	for _, tier := range buildCIA(model).Context.Tiers {
		if tier.Name == "1024k" && !tier.Admissible {
			t.Fatal("a measured experimental tier that fits is admissible")
		}
	}
	budget := 7.5
	model.DeviceVRAMGiB = &budget
	block = buildCIA(model)
	if block.Context.AutoCeiling != "32k" && block.Context.AutoCeiling != "64k" {
		t.Fatalf("ceiling = %s under a tight budget", block.Context.AutoCeiling)
	}
	for _, tier := range block.Context.Tiers {
		if tier.Tokens == 131072 && tier.Admissible {
			t.Fatalf("a tier over the device budget is admissible: %+v", tier)
		}
	}
}

func TestStatusAndCatalogAreStaticAndNeverTouchTheRouter(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	var calls int
	server, _ := newTierServer(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls++
		w.WriteHeader(http.StatusTeapot)
	}), nil, model)
	getModels(t, server, testInferenceToken)
	getModels(t, server, testClaudeGatewayToken)
	if calls != 0 {
		t.Fatalf("GET /v1/models reached the router %d times", calls)
	}
}
