package edge

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestRepositoryManifestTiersLoadWithTheirKeysAndWindows(t *testing.T) {
	model := repoModel(t, "qwen38-27b-agent-128k")
	if len(model.Tiers) != 3 {
		t.Fatalf("tiers = %d", len(model.Tiers))
	}
	want := []struct {
		name    string
		key     string
		tokens  int
		compact int
	}{
		{"32k", "qwen38-27b-agent-128k--32k", 32768, 23552},
		{"64k", "qwen38-27b-agent-128k--64k", 65536, 53248},
		// The largest non-experimental tier inherits the model-level threshold.
		{"128k", "qwen38-27b-agent-128k--128k", 131072, 114688},
	}
	for index, tier := range model.Tiers {
		if tier.Name != want[index].name || tier.Key != want[index].key || tier.Tokens != want[index].tokens || tier.CompactThreshold != want[index].compact {
			t.Errorf("tier %d = %+v, want %+v", index, tier, want[index])
		}
		if tier.MaxOutputTokens != 8192 || tier.PeakCommitGiB == nil || tier.PeakVRAMGiB == nil {
			t.Errorf("tier %s lost its envelope: %+v", tier.Name, tier)
		}
	}
	// The ceiling tier is what the model-level fields describe.
	ceiling := model.ceilingTier()
	if ceiling.Name != "128k" || *ceiling.PeakCommitGiB != *model.PeakCommitGiB || *ceiling.PeakVRAMGiB != *model.PeakVRAMGiB {
		t.Fatalf("the ceiling tier disagrees with the model-level fields: %+v", ceiling)
	}
	// A router key, a tier and a model resolve back to each other.
	if id, tier, ok := routerKeyOf([]Model{model}, "qwen38-27b-agent-128k--64k"); !ok || id != "qwen38-27b-agent-128k" || tier != "64k" {
		t.Fatalf("routerKeyOf = %q %q %v", id, tier, ok)
	}
	if _, _, ok := routerKeyOf([]Model{model}, "qwen38-27b-agent-128k"); ok {
		t.Fatal("the bare ID of a tiered model is not a router key")
	}
	if _, _, ok := routerKeyOf([]Model{model}, "some-other-model"); ok {
		t.Fatal("an unknown router key resolved")
	}
}

func TestRepositoryManifestExperimentalTiersAndPerTierOffload(t *testing.T) {
	gemma := repoModel(t, "gemma4-12b-qat-ud-q4xl-256k")
	var experimental *Tier
	for index := range gemma.Tiers {
		if gemma.Tiers[index].Experimental {
			experimental = &gemma.Tiers[index]
		}
	}
	// Since 2026-12-09 the experimental tier is 512k (YaRN 2): the old runtime capped the 1024k one at 256k,
	// and on the new runtime it does not fit the adapter.
	if experimental == nil || experimental.Name != "512k" {
		t.Fatalf("the experimental tier must be 512k: %+v", experimental)
	}
	if gemma.ceilingTier().Name != "256k" {
		t.Fatalf("an experimental tier became the ceiling: %s", gemma.ceilingTier().Name)
	}
	// Qwen 3.6 offloads MoE layers; its 128k tier overrides the count.
	qwen := repoModel(t, "qwen36-35b-a3b-huge-256k")
	for _, tier := range qwen.Tiers {
		if !tier.OffloadsTensors {
			t.Errorf("tier %s of an offloading model lost the offload flag", tier.Name)
		}
	}
	if qwen.Tiers[0].PeakCommitGiB == nil || *qwen.Tiers[0].PeakCommitGiB == *qwen.Tiers[1].PeakCommitGiB {
		t.Errorf("the 128k tier must carry its own commit figure: %+v", qwen.Tiers)
	}
}

func TestEveryRepositoryModelIsAdmissibleAtItsCeilingAndShapesConsistently(t *testing.T) {
	models, _, err := LoadModels(filepath.Join("..", "..", "config", "models.yaml"), "canary")
	if err != nil {
		t.Fatal(err)
	}
	for _, model := range models {
		ceiling := model.ceilingTier()
		if ceiling.Tokens != *model.ContextTokens {
			t.Errorf("%s: ceiling %d != model-level window %d", model.ID, ceiling.Tokens, *model.ContextTokens)
		}
		block := buildCIA(model)
		if block == nil || block.Context.AutoCeiling != ceiling.Name {
			t.Errorf("%s: cia ceiling = %+v", model.ID, block)
			continue
		}
		for _, tier := range block.Context.Tiers {
			if tier.CompactThresholdTokens <= 0 || tier.CompactThresholdTokens >= tier.Tokens || tier.MaxOutputTokens <= 0 {
				t.Errorf("%s: tier %+v has an unusable compaction threshold or output ceiling", model.ID, tier)
			}
		}
		if model.Shaping == nil {
			t.Errorf("%s has no shaping profile", model.ID)
			continue
		}
		// Every effort level a card lists is one the model can express, which is
		// what keeps the app from offering a level the server cannot translate.
		for name, mode := range model.Shaping.Modes {
			lists := append(append([]string{mode.Effort.Default}, mode.Effort.Selectable...), mode.Effort.Experimental...)
			for _, level := range lists {
				if level == "" || model.Shaping.Control.EffortVia == "none" {
					continue
				}
				if _, ok := model.Shaping.Control.Levels[level]; !ok {
					t.Errorf("%s %s mode lists effort %q, which reasoning_control does not express", model.ID, name, level)
				}
			}
		}
	}
}

func TestLoadModelsRejectsAnUnknownSamplingProfile(t *testing.T) {
	path := filepath.Join(t.TempDir(), "models.yaml")
	data := `provider:
  public_model: tier-model
models:
  - id: tier-model
    state: candidate
    deployments: [canary]
    sampling_profile: nonesuch
`
	if err := os.WriteFile(path, []byte(data), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, _, err := LoadModels(path, "canary"); err == nil || !strings.Contains(err.Error(), "nonesuch") {
		t.Fatalf("an unknown sampling profile must be a manifest error, got %v", err)
	}
}

func TestLoadModelsReadsPlacementsAndTheirOverrides(t *testing.T) {
	path := filepath.Join(t.TempDir(), "models.yaml")
	data := `provider:
  public_model: tier-model
models:
  - id: tier-model
    state: candidate
    deployments: [canary]
    context_tokens: 131072
    max_output_tokens: 8192
    compact_threshold_tokens: 114688
    cache_ram_mib: 4096
    resources: {peak_vram_gib: 10, peak_commit_gib: 12, peak_ram_gib: 11}
    placements:
      - name: 128k
        context_tokens: 131072
        resources: {peak_vram_gib: 10, peak_commit_gib: 12, peak_ram_gib: 11, provenance: measured}
      - name: 32k
        context_tokens: 32768
        compact_threshold_tokens: 20000
        cache_ram_mib: 1024
        moe_offload: {cpu_layers: 2}
        resources: {peak_vram_gib: 8, peak_commit_gib: 11, peak_ram_gib: 11, provenance: estimated}
      - name: 1024k
        context_tokens: 1048576
        experimental: true
        resources: {peak_vram_gib: 13, peak_commit_gib: 16, peak_ram_gib: 11, provenance: estimated}
`
	if err := os.WriteFile(path, []byte(data), 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	tiers := models[0].Tiers
	if len(tiers) != 3 || tiers[0].Name != "32k" || tiers[1].Name != "128k" || tiers[2].Name != "1024k" {
		t.Fatalf("tiers are not ascending: %+v", tiers)
	}
	small, large, huge := tiers[0], tiers[1], tiers[2]
	if small.CompactThreshold != 20000 || large.CompactThreshold != 114688 || huge.CompactThreshold != 1048576-2*8192 {
		t.Errorf("thresholds = %d %d %d", small.CompactThreshold, large.CompactThreshold, huge.CompactThreshold)
	}
	if *small.CacheRAMMiB != 1024 || *large.CacheRAMMiB != 4096 {
		t.Errorf("cache overrides = %d %d", *small.CacheRAMMiB, *large.CacheRAMMiB)
	}
	if !small.OffloadsTensors || large.OffloadsTensors {
		t.Errorf("offload flags = %v %v", small.OffloadsTensors, large.OffloadsTensors)
	}
	if !large.Measured || small.Measured || !huge.Experimental {
		t.Errorf("provenance or experimental flags wrong: %+v", tiers)
	}
	if got := models[0].ceilingTier().Name; got != "128k" {
		t.Errorf("ceiling = %s", got)
	}
}
