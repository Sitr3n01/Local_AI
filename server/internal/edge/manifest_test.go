package edge

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestLoadModelsPublishesEveryModelInEnvironment(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	data := []byte(`provider:
  public_model: local-coding
models:
  - id: local-coding
    state: candidate
    deployments: [canary]
  - id: local-fast
    state: candidate
    deployments: [canary]
  - id: retired-model
    state: retired
    deployments: []
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	if len(models) != 2 || models[0].ID != "local-coding" || models[1].ID != "local-fast" {
		t.Fatalf("published models = %+v", models)
	}
}

func TestLoadModelsPreservesQualifiedCapabilities(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	data := []byte(`provider:
  public_model: local-coding
models:
  - id: local-coding
    state: candidate
    deployments: [canary]
    capabilities:
      responses: false
      chat_completions: true
      streaming: true
      function_calling: true
      structured_output: false
      reasoning: true
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatalf("LoadModels: %v", err)
	}
	if len(models) != 1 {
		t.Fatalf("models = %+v", models)
	}
	got := models[0].Capabilities
	if got.Responses || !got.ChatCompletions || !got.Streaming || !got.FunctionCalling || got.StructuredOutput || !got.Reasoning {
		t.Fatalf("capabilities were not preserved from the YAML manifest: %+v", got)
	}
	if got.Vision {
		t.Fatalf("vision is absent from the manifest and must read as false: %+v", got)
	}
}

// ADR 0029: vision is read from the manifest and published in /v1/models only
// when it is true, so the public list of a model without it is unchanged.
func TestVisionIsReadFromTheManifestAndPublishedOnlyWhenTrue(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	data := []byte(`provider:
  public_model: sees
models:
  - id: sees
    state: candidate
    deployments: [canary]
    mmproj:
      artifact: {path: 'C:\models\mmproj-F16.gguf', bytes: 1, sha256: '00'}
    capabilities: {chat_completions: true, streaming: true, vision: true}
  - id: blind
    state: candidate
    deployments: [canary]
    capabilities: {chat_completions: true, streaming: true}
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatalf("LoadModels: %v", err)
	}
	if len(models) != 2 || !models[0].Capabilities.Vision || models[1].Capabilities.Vision {
		t.Fatalf("vision was not read per model: %+v", models)
	}
	for _, model := range models {
		published, err := json.Marshal(model.Capabilities)
		if err != nil {
			t.Fatal(err)
		}
		if got := strings.Contains(string(published), `"vision":true`); got != model.Capabilities.Vision {
			t.Fatalf("%s publishes %s", model.ID, published)
		}
	}
}

func TestRepositoryManifestExposesCanaryModels(t *testing.T) {
	path := filepath.Join("..", "..", "config", "models.yaml")
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatalf("LoadModels(%s): %v", path, err)
	}
	// Ordered and exact on purpose: this is the deployment's model list, and a
	// model appearing in it by accident is exactly what the assertion catches.
	// Extending it is a deliberate act, which is why adding the workstation
	// profiles required editing this line.
	//
	// Retired or manually removed models must not leak into this list. Historical
	// benchmark references can remain elsewhere, but the runtime allowlist is the
	// current inventory only.
	//
	// The list is the manifest order. Five untested candidates joined the four
	// original profiles and the HauhauCS Agent that the Eigent roster added
	// (dfa7668, which left this assertion at four and failing); they are
	// candidates on the canary deployment per docs/MODEL_PROMOTION.md, so they
	// belong to the allowlist even though no capability beyond plain chat has
	// been demonstrated for them.
	//
	// Coding-Monkey (gemma4-12b-coding-monkey-q4km) was the eleventh: a candidate
	// with every capability false, so the edge refuses all inference for it
	// until each contract is demonstrated.
	//
	// The owner's roster of 2026-12-04 retired the Qwen 3.6 and 3.8 profiles,
	// HauhauCS, Swift, byteshape and the Gemma 26B (their files were deleted), and
	// added the two Qwen 4 35B-A3B files as candidates on the b12973 runtime.
	// The definitive roster of 2026-12-08 moved them to the b13042 mix, because
	// the b12973 release ships without hipblas and never sees the GPU.
	//
	// On 2026-12-09 Coding-Monkey was retired (the owner kept only the
	// Uncensored outside the roster), and the Uncensored moved to the mix.
	want := []string{
		"gemma4-12b-qat-ud-q4xl-256k",
		"gptoss-20b-mxfp4-128k",
		"gemma4-12b-uncensored-q4km-256k",
		"qwen4-35b-a3b-iq3xxs-512k",
		"qwen4-35b-a3b-iq1m-512k",
	}
	if len(models) != len(want) {
		t.Fatalf("repository allowlist = %+v, want %d canary models", models, len(want))
	}
	for i, id := range want {
		if models[i].ID != id {
			t.Fatalf("repository allowlist[%d] = %q, want %q; full allowlist = %+v", i, models[i].ID, id, models)
		}
	}
}

func TestLoadModelsJoinsRuntimeVRAMBudgetAndHostMemoryFields(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	data := []byte(`provider:
  public_model: local-coding
runtimes:
  - id: amd-rocm-baseline
    device:
      vram_mib: 16304
      usable_vram_mib: 12990
      variant_vram_limit_mib: 12544
  - id: runtime-without-budget
    device: {}
models:
  - id: local-coding
    state: candidate
    deployments: [canary]
    runtime: amd-rocm-baseline
    cache_ram_mib: 6144
    tensor_overrides:
      - pattern: "blk\\.(4[4-9]|5[0-9]|6[0-3])\\.ffn_.*"
        buffer: CPU
    resources:
      peak_commit_gib: 22.5
      peak_vram_gib: 14.6
      peak_ram_gib: 12.4
  - id: local-fast
    state: candidate
    deployments: [canary]
    runtime: runtime-without-budget
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	if len(models) != 2 {
		t.Fatalf("models = %+v", models)
	}

	coding := models[0]
	if coding.UsableVRAMGiB == nil || *coding.UsableVRAMGiB != 12990.0/1024 || coding.VariantVRAMGiB == nil || *coding.VariantVRAMGiB != 12.25 {
		t.Fatalf("unexpected runtime limits for coding: %+v", coding)
	}
	if models[1].VariantVRAMGiB != nil {
		t.Fatal("missing variant limit invented a cap")
	}
	for _, fromTo := range [][2]string{{"12544", "12991"}, {"12544", "0"}, {"      usable_vram_mib: 12990", ""}} {
		invalid := strings.Replace(string(data), fromTo[0], fromTo[1], 1)
		if err := os.WriteFile(path, []byte(invalid), 0o600); err != nil {
			t.Fatal(err)
		}
		if _, _, err := LoadModels(path, "canary"); err == nil || !strings.Contains(err.Error(), "variant_vram_limit_mib") {
			t.Errorf("invalid limit %v accepted or misreported: %v", fromTo, err)
		}
	}
	if coding.DeviceVRAMGiB == nil || *coding.DeviceVRAMGiB != 16304.0/1024 {
		t.Errorf("device VRAM budget = %v, want %v", coding.DeviceVRAMGiB, 16304.0/1024)
	}
	if coding.PeakVRAMGiB == nil || *coding.PeakVRAMGiB != 14.6 {
		t.Errorf("peak VRAM = %v", coding.PeakVRAMGiB)
	}
	if coding.PeakRAMGiB == nil || *coding.PeakRAMGiB != 12.4 {
		t.Errorf("peak RAM = %v", coding.PeakRAMGiB)
	}
	if coding.CacheRAMMiB == nil || *coding.CacheRAMMiB != 6144 {
		t.Errorf("cache RAM = %v", coding.CacheRAMMiB)
	}
	if !coding.OffloadsTensors {
		t.Error("tensor_overrides did not mark the model as offloading")
	}

	// A runtime that declares no budget must leave admission unconstrained
	// rather than defaulting to some assumed device size.
	fast := models[1]
	if fast.DeviceVRAMGiB != nil {
		t.Errorf("absent vram_mib produced a budget: %v", *fast.DeviceVRAMGiB)
	}
	if fast.OffloadsTensors || fast.CacheRAMMiB != nil {
		t.Errorf("unexpected host-memory flags on %+v", fast)
	}
}

func TestLoadModelsDerivesOffloadFromTypedMoEPlacement(t *testing.T) {
	for _, testCase := range []struct {
		name       string
		placement  string
		offloads   bool
		wantStatus string
	}{
		{
			name:       "absent",
			placement:  "",
			offloads:   false,
			wantStatus: "",
		},
		{
			name: "cpu layers zero",
			placement: `    moe_offload:
      cpu_layers: 0
`,
			offloads:   false,
			wantStatus: `"moe_offload":{"cpu_layers":0}`,
		},
		{
			name: "cpu layers one",
			placement: `    moe_offload:
      cpu_layers: 1
`,
			offloads:   true,
			wantStatus: `"moe_offload":{"cpu_layers":1}`,
		},
		{
			name: "cpu layers four",
			placement: `    moe_offload:
      cpu_layers: 4
`,
			offloads:   true,
			wantStatus: `"moe_offload":{"cpu_layers":4}`,
		},
		{
			name: "cpu all",
			placement: `    moe_offload:
      cpu_all: true
`,
			offloads:   true,
			wantStatus: `"moe_offload":{"cpu_all":true}`,
		},
		{
			name: "tensor override only",
			placement: `    tensor_overrides:
      - pattern: "blk\\.(6[0-3])\\.ffn_.*"
        buffer: CPU
`,
			offloads:   true,
			wantStatus: "",
		},
		{
			name: "tensor override plus cpu layers",
			placement: `    moe_offload:
      cpu_layers: 4
    tensor_overrides:
      - pattern: "blk\\.(6[0-3])\\.ffn_.*"
        buffer: CPU
`,
			offloads:   true,
			wantStatus: `"moe_offload":{"cpu_layers":4}`,
		},
	} {
		t.Run(testCase.name, func(t *testing.T) {
			directory := t.TempDir()
			path := filepath.Join(directory, "models.yaml")
			data := []byte(`provider:
  public_model: local-coding
models:
  - id: local-coding
    state: candidate
    deployments: [canary]
` + testCase.placement)
			if err := os.WriteFile(path, data, 0o600); err != nil {
				t.Fatal(err)
			}
			models, _, err := LoadModels(path, "canary")
			if err != nil {
				t.Fatalf("LoadModels: %v", err)
			}
			if got := models[0].OffloadsTensors; got != testCase.offloads {
				t.Fatalf("OffloadsTensors = %v, want %v", got, testCase.offloads)
			}
			if testCase.wantStatus != "" {
				encoded, err := json.Marshal(models[0].Profile)
				if err != nil {
					t.Fatal(err)
				}
				if !strings.Contains(string(encoded), testCase.wantStatus) {
					t.Fatalf("profile summary %s does not contain %s", encoded, testCase.wantStatus)
				}
			}
		})
	}
}

func TestLoadModelsReturnsPublicModelRegardlessOfOrder(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	// public_model is deliberately the *second* entry.
	data := []byte(`provider:
  public_model: local-coding
models:
  - id: local-fast
    state: candidate
    deployments: [canary]
  - id: local-coding
    state: candidate
    deployments: [canary]
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	models, public, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	if public != "local-coding" {
		t.Fatalf("public model = %q, want local-coding", public)
	}
	if models[0].ID != "local-fast" {
		t.Fatalf("array order changed: %+v", models)
	}
}

// TestLoadModelsReportsProfileSummary covers the fields an operator needs to
// tell the three Qwen3.8 classes apart on /api/v1/status. Context alone does
// not: Deep and Agent differ by weights and cache precision, Agent and Huge by
// output ceiling and reasoning budget. A profile that reports only its context
// window is indistinguishable from the one next to it.
func TestLoadModelsReportsProfileSummary(t *testing.T) {
	directory := t.TempDir()
	path := filepath.Join(directory, "models.yaml")
	data := []byte(`provider:
  public_model: huge
runtimes:
  - id: rt
    device:
      vram_mib: 16304
models:
  - id: huge
    state: candidate
    deployments: [canary]
    runtime: rt
    context_tokens: 262144
    max_output_tokens: 32768
    image_tokens: 320
    n_predict: 32768
    reasoning_budget: 24576
    compact_threshold_tokens: 221184
    cache_type_k: q4_0
    cache_type_v: q4_0
    artifact:
      path: C:\IA\models\Qwen3.8-27B-GGUF\Qwen3.8-27B-UD-Q2_K_XL.gguf
  - id: plain
    state: candidate
    deployments: [canary]
    runtime: rt
    context_tokens: 32768
    max_output_tokens: 8192
    cache_type_k: q8_0
    cache_type_v: q8_0
    artifact:
      path: /models/other.gguf
`)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatalf("write manifest: %v", err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatalf("LoadModels: %v", err)
	}
	if len(models) != 2 {
		t.Fatalf("got %d models, want 2", len(models))
	}

	huge := models[0].Profile
	if huge.Weights != "Qwen3.8-27B-UD-Q2_K_XL" {
		t.Errorf("weights = %q, want the bare GGUF name without path or extension", huge.Weights)
	}
	if huge.CacheTypeK != "q4_0" || huge.CacheTypeV != "q4_0" {
		t.Errorf("cache types = %q/%q, want q4_0/q4_0", huge.CacheTypeK, huge.CacheTypeV)
	}
	for name, got := range map[string]*int{
		"max_output_tokens":        huge.MaxOutputTokens,
		"n_predict":                huge.NPredict,
		"reasoning_budget":         huge.ReasoningBudget,
		"compact_threshold_tokens": huge.CompactThreshold,
	} {
		if got == nil {
			t.Errorf("%s is nil, want it reported", name)
		}
	}
	if huge.ImageTokens == nil || *huge.ImageTokens != 320 {
		t.Errorf("image_tokens = %v, want 320", huge.ImageTokens)
	}
	if huge.ReasoningBudget != nil && *huge.ReasoningBudget != 24576 {
		t.Errorf("reasoning_budget = %d, want 24576", *huge.ReasoningBudget)
	}

	// A model that declares none of the optional fields must report them as
	// absent rather than as zero: unset and "zero tokens of thinking" are
	// different configurations and omitempty has to be able to tell them apart.
	plain := models[1].Profile
	if plain.NPredict != nil || plain.ReasoningBudget != nil || plain.CompactThreshold != nil || plain.ImageTokens != nil {
		t.Errorf("undeclared optional fields surfaced as set: %+v", plain)
	}
	if plain.Weights != "other" {
		t.Errorf("weights = %q, want %q", plain.Weights, "other")
	}
}
