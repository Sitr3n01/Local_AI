package edge

import (
	"encoding/hex"
	"fmt"
	"os"
	"reflect"
	"strings"

	"gopkg.in/yaml.v3"
)

type modelManifest struct {
	Provider struct {
		PublicModel string `yaml:"public_model"`
	} `yaml:"provider"`
	Runtimes         []manifestRuntime                  `yaml:"runtimes"`
	SamplingProfiles map[string]manifestSamplingProfile `yaml:"sampling_profiles"`
	Models           []manifestModel                    `yaml:"models"`
}

type manifestRuntime struct {
	Environment map[string]string `yaml:"environment"`
	Source      struct {
		ArchiveSHA256 string `yaml:"archive_sha256"`
	} `yaml:"source"`
	ID      string `yaml:"id"`
	State   string `yaml:"state"`
	Engine  string `yaml:"engine"`
	Variant string `yaml:"variant"`
	Device  struct {
		VRAMMiB        *int   `yaml:"vram_mib"`
		UsableVRAMMiB  *int   `yaml:"usable_vram_mib"`
		VariantVRAMMiB *int   `yaml:"variant_vram_limit_mib"`
		Backend        string `yaml:"backend"`
		Selector       string `yaml:"selector"`
		GPU            string `yaml:"gpu"`
	} `yaml:"device"`
	Artifact struct {
		Path   string `yaml:"path"`
		SHA256 string `yaml:"sha256"`
	} `yaml:"artifact"`
	Provenance *struct {
		SourceRepository string `yaml:"source_repository"`
		SourceRevision   string `yaml:"source_revision"`
		CheckpointFix    *struct {
			Reference string `yaml:"reference"`
			Evidence  string `yaml:"evidence"`
		} `yaml:"checkpoint_fix"`
	} `yaml:"provenance"`
}

type manifestMoEOffload struct {
	CPULayers *int  `yaml:"cpu_layers"`
	CPUAll    *bool `yaml:"cpu_all"`
}

type manifestSpec struct {
	DraftNUBatch *int   `yaml:"draft_n_ubatch"`
	Type         string `yaml:"type"`
	DraftNMax    *int   `yaml:"draft_n_max"`
}

type manifestModel struct {
	Threads      *int          `yaml:"threads"`
	PreloadTier  string        `yaml:"preload_tier"`
	BatchSize    int           `yaml:"batch_size"`
	UBatchSize   *int          `yaml:"ubatch_size"`
	ContextShift *bool         `yaml:"context_shift"`
	Spec         *manifestSpec `yaml:"spec_decoding"`
	MMProj       *struct {
		Offload *bool `yaml:"offload"`
	} `yaml:"mmproj"`
	ID               string   `yaml:"id"`
	DisplayName      string   `yaml:"display_name"`
	State            string   `yaml:"state"`
	Status           string   `yaml:"status"`
	Enabled          *bool    `yaml:"enabled"`
	OwnedBy          string   `yaml:"owned_by"`
	Deployments      []string `yaml:"deployments"`
	Runtime          string   `yaml:"runtime"`
	CacheRAMMiB      *int     `yaml:"cache_ram_mib"`
	ContextTokens    *int     `yaml:"context_tokens"`
	MaxOutputTokens  *int     `yaml:"max_output_tokens"`
	ImageTokens      *int     `yaml:"image_tokens"`
	NPredict         *int     `yaml:"n_predict"`
	ReasoningBudget  *int     `yaml:"reasoning_budget"`
	CompactThreshold *int     `yaml:"compact_threshold_tokens"`
	CacheTypeK       string   `yaml:"cache_type_k"`
	CacheTypeV       string   `yaml:"cache_type_v"`
	Artifact         struct {
		Path  string `yaml:"path"`
		Bytes *int64 `yaml:"bytes"`
	} `yaml:"artifact"`
	CtxCheckpoints    *int                `yaml:"ctx_checkpoints"`
	CheckpointMinStep *int                `yaml:"checkpoint_min_step"`
	MoEOffload        *manifestMoEOffload `yaml:"moe_offload"`
	// Presence, not content: the edge only needs to know that part of the model
	// lives outside VRAM, which makes an unmeasured capacity profile unsafe.
	TensorOverrides []struct {
		Pattern string `yaml:"pattern"`
	} `yaml:"tensor_overrides"`
	Resources struct {
		PeakCommitGiB *float64 `yaml:"peak_commit_gib"`
		PeakVRAMGiB   *float64 `yaml:"peak_vram_gib"`
		PeakRAMGiB    *float64 `yaml:"peak_ram_gib"`
	} `yaml:"resources"`
	Capabilities Capabilities `yaml:"capabilities"`

	// Context tiers and the per-model sampling and reasoning profile
	// (docs/adr/0024, 0027): the edge selects among the tiers and shapes
	// requests with the profile.
	WeightClass      string                          `yaml:"weight_class"`
	SamplingProfile  string                          `yaml:"sampling_profile"`
	ReasoningControl *manifestReasoningControl       `yaml:"reasoning_control"`
	EffortPolicy     map[string]manifestModeOverride `yaml:"effort_policy"`
	Placements       []manifestPlacement             `yaml:"placements"`
}

// manifestPlacement is one context tier of a model. The edge reads what it
// needs to judge the tier (its window, its resource envelope and the fields
// that change what it keeps in host memory); the rest stays in the manifest for
// the generator.
type manifestPlacement struct {
	Threads          *int                `yaml:"threads"`
	Name             string              `yaml:"name"`
	ContextTokens    *int                `yaml:"context_tokens"`
	Experimental     bool                `yaml:"experimental"`
	CompactThreshold *int                `yaml:"compact_threshold_tokens"`
	NPredict         *int                `yaml:"n_predict"`
	CacheRAMMiB      *int                `yaml:"cache_ram_mib"`
	MoEOffload       *manifestMoEOffload `yaml:"moe_offload"`
	TensorOverrides  []struct {
		Pattern string `yaml:"pattern"`
	} `yaml:"tensor_overrides"`
	Resources       placementResources `yaml:"resources"`
	Variants        []manifestVariant  `yaml:"variants"`
	UBatchSize      *int               `yaml:"ubatch_size"`
	CacheTypeK      string             `yaml:"cache_type_k"`
	CacheTypeV      string             `yaml:"cache_type_v"`
	ReasoningBudget *int               `yaml:"reasoning_budget"`
}

type placementResources struct {
	PeakVRAMGiB   *float64 `yaml:"peak_vram_gib"`
	PeakCommitGiB *float64 `yaml:"peak_commit_gib"`
	PeakRAMGiB    *float64 `yaml:"peak_ram_gib"`
	Provenance    string   `yaml:"provenance"`
}

type placementPreference struct {
	MinPromptTokens int `yaml:"min_prompt_tokens"`
	MaxOutputTokens int `yaml:"max_output_tokens"`
}

type manifestVariant struct {
	Runtime       *string              `yaml:"runtime"`
	PreferFor     *placementPreference `yaml:"prefer_for"`
	CacheRAMMiB   *int                 `yaml:"cache_ram_mib"`
	Threads       *int                 `yaml:"threads"`
	Name          string               `yaml:"name"`
	UBatchSize    *int                 `yaml:"ubatch_size"`
	MoEOffload    *manifestMoEOffload  `yaml:"moe_offload"`
	MMProjOffload *bool                `yaml:"mmproj_offload"`
	Spec          *manifestSpec        `yaml:"spec_decoding"`
	Resources     placementResources   `yaml:"resources"`
}

// weightsName reduces a GGUF path to the filename an operator recognises. The
// full path is deliberately not reported: /api/v1/status is reachable by the
// MCP adapter, and a local filesystem layout is not something it needs.
func weightsName(path string) string {
	trimmed := strings.TrimSpace(path)
	if trimmed == "" {
		return ""
	}
	if idx := strings.LastIndexAny(trimmed, `\/`); idx >= 0 {
		trimmed = trimmed[idx+1:]
	}
	return strings.TrimSuffix(trimmed, ".gguf")
}

// LoadModels reads the generated, version-controlled source of truth used to
// construct the public model allowlist for one explicit deployment. It also
// returns provider.public_model, because array order carries no meaning: the
// public model is named, not positional.
func LoadModels(path, environment string) ([]Model, string, error) {
	environment = strings.ToLower(strings.TrimSpace(environment))
	if environment != "canary" && environment != "final" {
		return nil, "", errorsForManifest("environment must be canary or final")
	}
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, "", fmt.Errorf("read models config: %w", err)
	}
	var manifest modelManifest
	decoder := yaml.NewDecoder(strings.NewReader(string(data)))
	decoder.KnownFields(false)
	if err := decoder.Decode(&manifest); err != nil {
		return nil, "", fmt.Errorf("decode models config: %w", err)
	}

	publicModel := strings.TrimSpace(manifest.Provider.PublicModel)
	if publicModel == "" {
		return nil, "", errorsForManifest("provider.public_model is required")
	}
	deviceVRAM := make(map[string]*float64, len(manifest.Runtimes))
	usableVRAM := make(map[string]*float64, len(manifest.Runtimes))
	variantVRAM := make(map[string]*float64, len(manifest.Runtimes))
	runtimes := make(map[string]manifestRuntime, len(manifest.Runtimes))
	for _, runtime := range manifest.Runtimes {
		id := strings.TrimSpace(runtime.ID)
		if id == "" {
			continue
		}
		if _, duplicate := runtimes[id]; duplicate {
			return nil, "", errorsForManifest(fmt.Sprintf("duplicate runtime ID %q", id))
		}
		if runtime.Device.VRAMMiB != nil {
			budget := float64(*runtime.Device.VRAMMiB) / 1024
			deviceVRAM[id] = &budget
		}
		if runtime.Device.UsableVRAMMiB != nil && *runtime.Device.UsableVRAMMiB > 0 {
			ceiling := float64(*runtime.Device.UsableVRAMMiB) / 1024
			usableVRAM[id] = &ceiling
		}
		if cap := runtime.Device.VariantVRAMMiB; cap != nil {
			if *cap <= 0 || runtime.Device.UsableVRAMMiB == nil || *cap > *runtime.Device.UsableVRAMMiB {
				return nil, "", fmt.Errorf("runtime %q variant_vram_limit_mib must be positive and within usable_vram_mib", id)
			}
			variantVRAM[id] = floatPointer(float64(*cap) / 1024)
		}
		runtimes[id] = runtime
	}

	seen := make(map[string]struct{})
	models := make([]Model, 0, len(manifest.Models))
	publicFound := false
	for _, entry := range manifest.Models {
		id := strings.TrimSpace(entry.ID)
		if id == "" {
			return nil, "", errorsForManifest("model ID cannot be empty")
		}
		if _, duplicate := seen[id]; duplicate {
			return nil, "", errorsForManifest(fmt.Sprintf("duplicate model ID %q", id))
		}
		seen[id] = struct{}{}
		state := strings.ToLower(strings.TrimSpace(entry.State))
		if state == "" {
			state = strings.ToLower(strings.TrimSpace(entry.Status))
		}
		enabled := entry.Enabled == nil || *entry.Enabled
		if !enabled || state == "retired" || state == "disabled" {
			if id == publicModel {
				return nil, "", errorsForManifest(fmt.Sprintf("public model %q is disabled or retired", id))
			}
			continue
		}
		if state != "candidate" && state != "qualified" && state != "enabled" {
			return nil, "", errorsForManifest(fmt.Sprintf("model %q has unsupported state %q", id, state))
		}
		if !containsDeployment(entry.Deployments, environment) {
			continue
		}
		if environment == "final" && state == "candidate" {
			return nil, "", errorsForManifest(fmt.Sprintf("candidate model %q cannot be deployed to final", id))
		}
		ownedBy := strings.TrimSpace(entry.OwnedBy)
		if ownedBy == "" {
			ownedBy = "local"
		}
		moeOffload := summarizeMoEOffload(entry.MoEOffload)
		shaping, err := buildShaping(entry, manifest.SamplingProfiles)
		if err != nil {
			return nil, "", errorsForManifest(err.Error())
		}
		offloads := len(entry.TensorOverrides) > 0 || moeOffload.Offloads()
		tiers, err := buildTiers(entry, offloads, runtimes)
		if err != nil {
			return nil, "", errorsForManifest(err.Error())
		}
		var summary RuntimeSummary
		if runtime, ok := runtimes[strings.TrimSpace(entry.Runtime)]; ok {
			summary = summarizeRuntime(runtime)
		}
		models = append(models, Model{
			Tiers:           tiers,
			PreloadTier:     entry.PreloadTier,
			Shaping:         shaping,
			ID:              id,
			Object:          "model",
			OwnedBy:         ownedBy,
			DisplayName:     strings.TrimSpace(entry.DisplayName),
			Capabilities:    entry.Capabilities,
			State:           state,
			Deployments:     append([]string(nil), entry.Deployments...),
			PeakCommitGiB:   entry.Resources.PeakCommitGiB,
			PeakVRAMGiB:     entry.Resources.PeakVRAMGiB,
			PeakRAMGiB:      entry.Resources.PeakRAMGiB,
			DeviceVRAMGiB:   deviceVRAM[strings.TrimSpace(entry.Runtime)],
			UsableVRAMGiB:   usableVRAM[strings.TrimSpace(entry.Runtime)],
			VariantVRAMGiB:  variantVRAM[strings.TrimSpace(entry.Runtime)],
			CacheRAMMiB:     entry.CacheRAMMiB,
			OffloadsTensors: offloads,
			ArtifactPath:    strings.TrimSpace(entry.Artifact.Path),
			ArtifactBytes:   entry.Artifact.Bytes,
			Runtime:         summary,
			ContextTokens:   entry.ContextTokens,
			Profile:         entry.profile(),
			Checkpoints: CheckpointSummary{
				Count:   entry.CtxCheckpoints,
				MinStep: entry.CheckpointMinStep,
			},
		})
		if id == publicModel {
			publicFound = true
		}
	}
	if !publicFound {
		return nil, "", errorsForManifest(fmt.Sprintf("provider.public_model %q is not deployed to %s", publicModel, environment))
	}
	return models, publicModel, nil
}

// A private key may change builds, never the adapter admission is budgeting
// for. The generator verifies the archive and executable pins at acquisition
// and deployment. Here we only need their identities, never their file bytes.
func placementRuntime(entry manifestModel, id, key string, runtimes map[string]manifestRuntime) (*RuntimeSummary, error) {
	base, known := runtimes[entry.Runtime]
	other, found := runtimes[id]
	if !known || !found || id == "" || other.ID != id {
		return nil, fmt.Errorf("variant %q has unknown runtime %q or base %q", key, id, entry.Runtime)
	}
	if other.State != "enabled" && other.State != "qualified" &&
		(other.State != "candidate" || containsDeployment(entry.Deployments, "final")) {
		return nil, fmt.Errorf("variant %q cannot use runtime %q in state %q", key, id, other.State)
	}
	summary := summarizeRuntime(other)
	if summarizeRuntime(base).Variant != "upstream" || summary.Variant != "upstream" ||
		base.Engine != "llama.cpp" || other.Engine != base.Engine || other.Artifact.Path == "" ||
		strings.EqualFold(base.Artifact.Path, other.Artifact.Path) {
		return nil, fmt.Errorf("variant %q requires a separately pinned release runtime", key)
	}
	for _, hash := range []string{other.Artifact.SHA256, other.Source.ArchiveSHA256} {
		if _, err := hex.DecodeString(hash); len(hash) != 64 || err != nil {
			return nil, fmt.Errorf("variant %q runtime %q lacks a valid SHA-256 pin", key, id)
		}
	}
	d := base.Device
	hip := base.Environment["HIP_VISIBLE_DEVICES"]
	if d.VRAMMiB == nil || *d.VRAMMiB <= 0 || d.VariantVRAMMiB == nil || d.UsableVRAMMiB == nil ||
		d.Backend == "" || d.Selector == "" || d.GPU == "" || !reflect.DeepEqual(d, other.Device) ||
		hip == "" || hip != other.Environment["HIP_VISIBLE_DEVICES"] {
		return nil, fmt.Errorf("variant %q runtime %q must match the base device and GPU limits", key, id)
	}
	return &summary, nil
}

// summarizeRuntime reduces a manifest runtime to what an operator needs to tell
// two builds apart at a glance, and nothing more. The installation path is
// deliberately absent: it identifies the machine rather than the runtime, and
// the runtime's identity is its repository, commit, and artifact hash.
//
// The artifact hash is abbreviated. The full value lives in the manifest, which
// is where a verification belongs; twelve hex digits are enough to notice that
// the running build is not the one that was qualified.
func summarizeRuntime(runtime manifestRuntime) RuntimeSummary {
	summary := RuntimeSummary{
		ID:      strings.TrimSpace(runtime.ID),
		State:   strings.ToLower(strings.TrimSpace(runtime.State)),
		Engine:  strings.TrimSpace(runtime.Engine),
		Variant: strings.ToLower(strings.TrimSpace(runtime.Variant)),
		Backend: strings.TrimSpace(runtime.Device.Backend),
	}
	if summary.Variant == "" {
		// Every runtime that predates fork support is an upstream release
		// build, and reporting it as unknown would make the distinction the
		// field exists to draw look absent rather than settled.
		summary.Variant = "upstream"
	}
	if sha := strings.ToLower(strings.TrimSpace(runtime.Artifact.SHA256)); len(sha) >= 12 {
		summary.ArtifactSHA256Prefix = sha[:12]
	}
	if runtime.Provenance != nil {
		summary.SourceRepository = strings.TrimSpace(runtime.Provenance.SourceRepository)
		summary.Commit = strings.ToLower(strings.TrimSpace(runtime.Provenance.SourceRevision))
		if fix := runtime.Provenance.CheckpointFix; fix != nil && strings.TrimSpace(fix.Evidence) != "" {
			// Capability, not configuration: it records that this build was
			// shown to restore checkpoints on a hybrid/recurrent model, which is
			// the reason a checkpoint configuration on it means anything.
			summary.CheckpointCapable = true
			summary.CheckpointFixReference = strings.TrimSpace(fix.Reference)
		}
	}
	return summary
}

func (entry manifestModel) profile() ProfileSummary {
	p := ProfileSummary{
		Threads: entry.Threads, CacheRAMMiB: entry.CacheRAMMiB,
		MaxOutputTokens:  entry.MaxOutputTokens,
		ImageTokens:      entry.ImageTokens,
		NPredict:         entry.NPredict,
		ReasoningBudget:  entry.ReasoningBudget,
		CompactThreshold: entry.CompactThreshold,
		CacheTypeK:       strings.TrimSpace(entry.CacheTypeK),
		CacheTypeV:       strings.TrimSpace(entry.CacheTypeV),
		Weights:          weightsName(entry.Artifact.Path),
		UBatchSize:       entry.UBatchSize,
	}
	if moe := summarizeMoEOffload(entry.MoEOffload); moe.Configured() {
		p.MoEOffload = &moe
	}
	if entry.MMProj != nil {
		on := entry.MMProj.Offload == nil || *entry.MMProj.Offload
		p.MMProjOffload = &on
	}
	if entry.Spec != nil {
		p.DraftNMax = entry.Spec.DraftNMax
		p.DraftNUBatch = entry.Spec.DraftNUBatch
	}
	return p
}

func summarizeMoEOffload(raw *manifestMoEOffload) MoEOffloadSummary {
	if raw == nil {
		return MoEOffloadSummary{}
	}
	return MoEOffloadSummary{
		CPULayers: raw.CPULayers,
		CPUAll:    raw.CPUAll,
	}
}

func containsDeployment(deployments []string, wanted string) bool {
	for _, deployment := range deployments {
		if strings.EqualFold(strings.TrimSpace(deployment), wanted) {
			return true
		}
	}
	return false
}

func errorsForManifest(message string) error {
	return fmt.Errorf("invalid models config: %s", message)
}
