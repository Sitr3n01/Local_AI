package edge

import (
	"fmt"
	"regexp"
	"sort"
	"strings"
)

// Public windows and internal router keys are shared with scripts/v2/Common.ps1.
// An optional variant suffix distinguishes processes serving the same window.
// See ADRs 0024 and 0031.

var (
	routerIDPattern    = regexp.MustCompile(`^[a-z0-9][a-z0-9._-]{1,63}$`)
	tierNamePattern    = regexp.MustCompile(`^[0-9]+k$`)
	variantNamePattern = regexp.MustCompile(`^[a-z][a-z0-9]{0,15}$`)
)

const routerKeySeparator = "--"

// PlacementRouterKey returns the router key of one context tier of a model.
//
// The key is itself a model id as far as llama-swap is concerned, so it has to
// satisfy the id pattern, and the separator is reserved: an id that already
// contains it could collide with another model's tier key, which is why the
// manifest semantics refuse such an id. testdata/router-keys.json is read by
// both this package's tests and Test-V2Manifest.ps1, so the two
// implementations cannot drift.
func PlacementRouterKey(id, tier string) (string, error) {
	if !routerIDPattern.MatchString(id) {
		return "", fmt.Errorf("model id %q is not a valid model id", id)
	}
	if strings.Contains(id, routerKeySeparator) {
		return "", fmt.Errorf("model id %q contains the reserved separator %q", id, routerKeySeparator)
	}
	if !tierNamePattern.MatchString(tier) {
		return "", fmt.Errorf("tier name %q of model %q is not digits followed by k", tier, id)
	}
	key := id + routerKeySeparator + tier
	if len(key) > 64 {
		return "", fmt.Errorf("router key %q is %d characters; the id pattern allows 64", key, len(key))
	}
	if !routerIDPattern.MatchString(key) {
		return "", fmt.Errorf("router key %q does not match the model id pattern", key)
	}
	return key, nil
}

// variantRouterKey extends a validated key without changing its public tier.
func variantRouterKey(base, variant string) (string, error) {
	key := base + routerKeySeparator + variant
	if !variantNamePattern.MatchString(variant) || len(key) > 64 {
		return "", fmt.Errorf("invalid variant key %q", key)
	}
	return key, nil
}

// Tier is one context window of a model, served as its own router process.
// Name is the tier's token count in 1024-token units followed by k ("64k");
// Key is the router key llama-swap knows it by. Experimental tiers are served
// only when a request names them, and Measured says the resource figures are
// not estimates any more.
type Tier struct {
	Runtime          *RuntimeSummary // nil inherits the public model's build
	Variant          string
	Variants         []Tier
	PreferFor        *placementPreference
	Profile          *ProfileSummary
	Name             string
	Key              string
	Tokens           int
	MaxOutputTokens  int
	CompactThreshold int
	Experimental     bool
	Measured         bool

	PeakVRAMGiB     *float64
	PeakCommitGiB   *float64
	PeakRAMGiB      *float64
	CacheRAMMiB     *int
	OffloadsTensors bool
	NPredict        *int
}

// tierNameFor names a window the way the contract does: 65536 is "64k".
func tierNameFor(tokens int) string {
	if tokens <= 0 {
		return ""
	}
	return fmt.Sprintf("%dk", tokens/1024)
}

// defaultCompactThreshold is what a tier that states none inherits: the window
// less two full outputs, which is exactly what the manifest states for the 128k
// Qwen 3.8 tier. A model with no output ceiling keeps an eighth of the window.
func defaultCompactThreshold(tokens, maxOutput int) int {
	if tokens <= 0 {
		return 0
	}
	if maxOutput > 0 && tokens > 2*maxOutput {
		return tokens - 2*maxOutput
	}
	return tokens - tokens/8
}

// tierList is the model's tiers, ascending. A model that declares none has one
// implicit tier keyed by its own ID, built from the model-level fields.
func (m Model) tierList() []Tier {
	if len(m.Tiers) > 0 {
		return m.Tiers
	}
	tier := Tier{
		Key:             m.ID,
		PeakVRAMGiB:     m.PeakVRAMGiB,
		PeakCommitGiB:   m.PeakCommitGiB,
		PeakRAMGiB:      m.PeakRAMGiB,
		CacheRAMMiB:     m.CacheRAMMiB,
		OffloadsTensors: m.OffloadsTensors,
		NPredict:        m.Profile.NPredict,
	}
	if m.ContextTokens != nil {
		tier.Tokens = *m.ContextTokens
		tier.Name = tierNameFor(tier.Tokens)
	}
	if m.Profile.MaxOutputTokens != nil {
		tier.MaxOutputTokens = *m.Profile.MaxOutputTokens
	}
	if m.Profile.CompactThreshold != nil {
		tier.CompactThreshold = *m.Profile.CompactThreshold
	} else {
		tier.CompactThreshold = defaultCompactThreshold(tier.Tokens, tier.MaxOutputTokens)
	}
	return []Tier{tier}
}

// hasTiers reports whether the model has more than one window to choose from.
func (m Model) hasTiers() bool { return len(m.Tiers) >= 2 }

func (m Model) tierByName(name string) (Tier, bool) {
	name = strings.ToLower(strings.TrimSpace(name))
	if name == "" {
		return Tier{}, false
	}
	for _, tier := range m.tierList() {
		if tier.Name == name {
			return tier, true
		}
	}
	return Tier{}, false
}

// Slot names are internal. Request headers always go through tierByName.
func slotName(name, variant string) string {
	if variant != "" {
		return name + routerKeySeparator + variant
	}
	return name
}

func (m Model) tierBySlot(slot string) (Tier, bool) {
	name, variant, hasVariant := strings.Cut(slot, routerKeySeparator)
	base, ok := m.tierByName(name)
	if !ok || !hasVariant {
		return base, ok
	}
	for _, v := range base.Variants {
		if v.Variant == variant {
			return v, true
		}
	}
	return Tier{}, false
}

// viewOf is the model as it is at one tier: the same identity, with the
// resource figures and the window of that tier. Admission and the telemetry
// reason about this view, so a tier is judged on its own footprint.
func (m Model) viewOf(tier Tier) Model {
	view := m
	view.Tier = tier.Name
	view.Variant = tier.Variant
	if tier.Runtime != nil {
		view.Runtime = *tier.Runtime
	}
	if tier.Variant != "" && m.VariantVRAMGiB != nil && m.UsableVRAMGiB != nil && *m.VariantVRAMGiB < *m.UsableVRAMGiB {
		view.UsableVRAMGiB = m.VariantVRAMGiB
	}
	if tier.Profile != nil {
		view.Profile = *tier.Profile
	}
	view.RouterKey = tier.Key
	view.PeakVRAMGiB = tier.PeakVRAMGiB
	view.PeakCommitGiB = tier.PeakCommitGiB
	view.PeakRAMGiB = tier.PeakRAMGiB
	view.CacheRAMMiB = tier.CacheRAMMiB
	view.OffloadsTensors = tier.OffloadsTensors
	if tier.Tokens > 0 {
		tokens := tier.Tokens
		view.ContextTokens = &tokens
	}
	view.Profile.NPredict = tier.NPredict
	if tier.CompactThreshold > 0 {
		compact := tier.CompactThreshold
		view.Profile.CompactThreshold = &compact
	}
	return view
}

// staticallyAdmissible is the part of admission that depends on the manifest
// alone: a complete resource profile that fits the declared device budget. It
// is what the catalog publishes; live headroom is judged at request time.
func staticallyAdmissible(view Model) bool {
	return len(missingProfileFields(view)) == 0 && !exceedsVRAMBudget(view)
}

// ceilingTier is the largest non-experimental tier that passes static
// admission: the window automatic selection may grow to, and the one a client
// is told to size its prompts to. When nothing passes, the smallest
// non-experimental tier stands in, so a refusal names a real window.
func (m Model) ceilingTier() Tier {
	tiers := m.tierList()
	var smallest, best *Tier
	for index := range tiers {
		tier := &tiers[index]
		if tier.Experimental {
			continue
		}
		if smallest == nil {
			smallest = tier
		}
		if staticallyAdmissible(m.viewOf(*tier)) {
			best = tier
		}
	}
	switch {
	case best != nil:
		return *best
	case smallest != nil:
		return *smallest
	default:
		return tiers[len(tiers)-1]
	}
}

// routerKeyOf resolves a router key back to the public model and tier it
// serves. Keys that are not the model's own ID or one of its tiers resolve to
// nothing, which keeps unknown router processes out of every report.
func routerKeyOf(models []Model, key string) (modelID, tier string, ok bool) {
	for _, model := range models {
		for _, candidate := range model.tierList() {
			if candidate.Key == key {
				return model.ID, candidate.Name, true
			}
			for _, v := range candidate.Variants {
				if v.Key == key {
					return model.ID, slotName(v.Name, v.Variant), true
				}
			}
		}
	}
	return "", "", false
}

// Keep target and draft microbatches outside the known hybrid slowdown range.
func validMicrobatch(size, batch int) bool {
	return size >= 1 && size <= batch && (size < 65 || size > 256)
}

// buildTiers reads a manifest model's placements into tiers. A model without
// placements has none: tierList then supplies the implicit one. The model-level
// resource figures are what a tier inherits when it states none, which for the
// largest non-experimental tier is exactly what the manifest requires of it.
func buildTiers(entry manifestModel, modelOffloads bool, runtimes map[string]manifestRuntime) ([]Tier, error) {
	if entry.Spec != nil && entry.Spec.DraftNUBatch != nil && !validMicrobatch(*entry.Spec.DraftNUBatch, entry.BatchSize) {
		return nil, fmt.Errorf("model %q has invalid draft_n_ubatch", entry.ID)
	}
	if entry.PreloadTier != "" && len(entry.Placements) < 2 {
		return nil, fmt.Errorf("model %q preload_tier requires placements", entry.ID)
	}
	if len(entry.Placements) == 0 {
		return nil, nil
	}
	maxOutput := 0
	if entry.MaxOutputTokens != nil {
		maxOutput = *entry.MaxOutputTokens
	}
	// The model-level compact threshold describes the largest non-experimental
	// tier, so only that tier inherits it.
	largest := -1
	for index, placement := range entry.Placements {
		if !placement.Experimental && placement.ContextTokens != nil {
			if largest < 0 || *placement.ContextTokens > *entry.Placements[largest].ContextTokens {
				largest = index
			}
		}
	}
	tiers := make([]Tier, 0, len(entry.Placements))
	for index, placement := range entry.Placements {
		if placement.ContextTokens == nil || *placement.ContextTokens <= 0 {
			return nil, fmt.Errorf("model %q placement %q has no context_tokens", entry.ID, placement.Name)
		}
		key, err := PlacementRouterKey(entry.ID, placement.Name)
		if err != nil {
			return nil, err
		}
		tier := Tier{
			Name:            placement.Name,
			Key:             key,
			Tokens:          *placement.ContextTokens,
			MaxOutputTokens: maxOutput,
			Experimental:    placement.Experimental,
			Measured:        strings.EqualFold(placement.Resources.Provenance, "measured"),
			PeakVRAMGiB:     orFloat(placement.Resources.PeakVRAMGiB, entry.Resources.PeakVRAMGiB),
			PeakCommitGiB:   orFloat(placement.Resources.PeakCommitGiB, entry.Resources.PeakCommitGiB),
			PeakRAMGiB:      orFloat(placement.Resources.PeakRAMGiB, entry.Resources.PeakRAMGiB),
			CacheRAMMiB:     placement.CacheRAMMiB,
			NPredict:        placement.NPredict,
		}
		if tier.CacheRAMMiB == nil {
			tier.CacheRAMMiB = entry.CacheRAMMiB
		}
		if tier.NPredict == nil {
			tier.NPredict = entry.NPredict
		}
		switch {
		case len(placement.TensorOverrides) > 0:
			tier.OffloadsTensors = true
		case placement.MoEOffload != nil:
			tier.OffloadsTensors = summarizeMoEOffload(placement.MoEOffload).Offloads()
		default:
			tier.OffloadsTensors = modelOffloads
		}
		switch {
		case placement.CompactThreshold != nil:
			tier.CompactThreshold = *placement.CompactThreshold
		case index == largest && entry.CompactThreshold != nil:
			tier.CompactThreshold = *entry.CompactThreshold
		default:
			tier.CompactThreshold = defaultCompactThreshold(tier.Tokens, maxOutput)
		}
		profile := entry.profile()
		profile.CacheRAMMiB = tier.CacheRAMMiB
		if placement.Threads != nil {
			profile.Threads = placement.Threads
		}
		if placement.UBatchSize != nil {
			profile.UBatchSize = placement.UBatchSize
		}
		if placement.CacheTypeK != "" {
			profile.CacheTypeK = placement.CacheTypeK
		}
		if placement.CacheTypeV != "" {
			profile.CacheTypeV = placement.CacheTypeV
		}
		if placement.ReasoningBudget != nil {
			profile.ReasoningBudget = placement.ReasoningBudget
		}
		if placement.MoEOffload != nil {
			moe := summarizeMoEOffload(placement.MoEOffload)
			profile.MoEOffload = &moe
			tier.OffloadsTensors = tier.OffloadsTensors || len(entry.TensorOverrides) > 0
		}
		tier.Profile = &profile
		tier.Variants, err = buildVariants(entry, placement, tier, runtimes)
		if err != nil {
			return nil, err
		}
		tiers = append(tiers, tier)
	}
	sort.SliceStable(tiers, func(i, j int) bool { return tiers[i].Tokens < tiers[j].Tokens })
	if entry.PreloadTier != "" {
		tier, ok := (Model{Tiers: tiers}).tierByName(entry.PreloadTier)
		if !ok || tier.Experimental || entry.PreloadTier != tier.Name {
			return nil, fmt.Errorf("model %q preload_tier must name a stable tier", entry.ID)
		}
	}
	return tiers, nil
}

func orFloat(value, fallback *float64) *float64 {
	if value != nil {
		return value
	}
	return fallback
}

// buildVariants fixes the launch fields and measured envelope together. A
// variant inherits the tier's context, KV types, limits and tensor overrides.
func buildVariants(entry manifestModel, placement manifestPlacement, base Tier, runtimes map[string]manifestRuntime) ([]Tier, error) {
	if len(placement.Variants) == 0 {
		return nil, nil
	}
	if base.Experimental || len(placement.Variants) > 9 || len(entry.Placements) < 2 {
		return nil, fmt.Errorf("invalid variants for tier %q", base.Key)
	}
	seen := make(map[string]bool)
	var result []Tier
	for _, v := range placement.Variants {
		key, err := variantRouterKey(base.Key, v.Name)
		if err != nil {
			return nil, err
		}
		if seen[key] {
			return nil, fmt.Errorf("duplicate variant key %q", key)
		}
		seen[key] = true
		if p := v.PreferFor; p != nil && (p.MinPromptTokens < 1 || p.MaxOutputTokens < 1 || p.MinPromptTokens > base.Tokens-p.MaxOutputTokens) {
			return nil, fmt.Errorf("invalid prefer_for in variant %q", key)
		}
		r := v.Resources
		if r.Provenance != "measured" || r.PeakRAMGiB == nil || !finitePositive(*r.PeakRAMGiB) ||
			r.PeakVRAMGiB == nil || !finitePositive(*r.PeakVRAMGiB) ||
			r.PeakCommitGiB == nil || !finitePositive(*r.PeakCommitGiB) {
			return nil, fmt.Errorf("variant %q requires measured VRAM, RAM and commit", key)
		}
		if v.UBatchSize == nil || !validMicrobatch(*v.UBatchSize, entry.BatchSize) {
			return nil, fmt.Errorf("invalid ubatch_size for variant %q", key)
		}
		moe := summarizeMoEOffload(v.MoEOffload)
		if (moe.CPULayers == nil) == (moe.CPUAll == nil) || (moe.CPULayers != nil && *moe.CPULayers < 0) || (moe.CPUAll != nil && !*moe.CPUAll) {
			return nil, fmt.Errorf("invalid moe_offload for variant %q", key)
		}
		p := *base.Profile
		p.UBatchSize = v.UBatchSize
		if v.Threads != nil {
			if *v.Threads < 1 || *v.Threads > 256 {
				return nil, fmt.Errorf("invalid threads for variant %q", key)
			}
			p.Threads = v.Threads
		}
		if v.CacheRAMMiB != nil {
			if *v.CacheRAMMiB < 0 {
				return nil, fmt.Errorf("invalid cache_ram_mib for variant %q", key)
			}
			p.CacheRAMMiB = v.CacheRAMMiB
		}
		p.MoEOffload = &moe
		if v.MMProjOffload != nil {
			if entry.MMProj == nil {
				return nil, fmt.Errorf("variant %q requires a projector", key)
			}
			p.MMProjOffload = v.MMProjOffload
		}
		if d := v.Spec; d != nil {
			if entry.ContextShift == nil || *entry.ContextShift || d.Type != "draft-mtp" || d.DraftNMax == nil || *d.DraftNMax < 1 || *d.DraftNMax > 16 {
				return nil, fmt.Errorf("invalid spec_decoding or context_shift for variant %q", key)
			}
			if d.DraftNUBatch != nil && !validMicrobatch(*d.DraftNUBatch, entry.BatchSize) {
				return nil, fmt.Errorf("invalid draft_n_ubatch for variant %q", key)
			}
			p.DraftNMax, p.DraftNUBatch = d.DraftNMax, d.DraftNUBatch
		}
		t := base
		if v.Runtime != nil {
			t.Runtime, err = placementRuntime(entry, *v.Runtime, key, runtimes)
			if err != nil {
				return nil, err
			}
		}
		t.Profile = &p
		t.PreferFor = v.PreferFor
		t.CacheRAMMiB = p.CacheRAMMiB
		t.Key, t.Variant, t.Measured = key, v.Name, true
		t.PeakVRAMGiB, t.PeakRAMGiB, t.PeakCommitGiB = r.PeakVRAMGiB, r.PeakRAMGiB, r.PeakCommitGiB
		t.OffloadsTensors = moe.Offloads() || len(entry.TensorOverrides) > 0 || len(placement.TensorOverrides) > 0
		result = append(result, t)
	}
	return result, nil
}
