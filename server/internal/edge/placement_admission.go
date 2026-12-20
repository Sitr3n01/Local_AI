package edge

import (
	"context"
	"errors"
	"net/http"
	"time"
)

// Admission uses one sample across all alternatives. Re-sample after an
// unload so that projected reclaim can never authorize the incoming process.
type admissionSample struct {
	routerSnapshot
	memory    memorySnapshot
	metricErr error
	gpu       gpuMemorySnapshot
	gpuErr    error
}

type placementChoice struct {
	tier     Tier
	view     Model
	capacity capacityStatus
}

// A bare model ID does not identify the process behind a window with
// alternatives. If the running list is unavailable or ambiguous, guessing
// the base key can discard a hot prefix or unload the wrong process.
func (r routerSnapshot) placementError(model Model) error {
	_, running := r.running[model.ID]
	if r.err == nil && (!running || r.tiers[model.ID] != "") {
		return nil
	}
	if model.hasVariants() {
		return errors.New("cannot identify the resident placement")
	}
	return nil
}

func (m Model) hasVariants() bool {
	for _, t := range m.Tiers {
		if len(t.Variants) != 0 {
			return true
		}
	}
	return false
}

// Polling and hot reuse share the cached reading. Get fresh counters for
// a cold start or a swap, including the decision following an unload.
func (s *Server) admissionReading(snapshot routerSnapshot, cold bool) admissionSample {
	sample := admissionSample{routerSnapshot: snapshot}
	sample.memory, sample.metricErr = s.memoryStatus()
	if cold && s.cfg.VRAMAdmission && s.gpuMemory != nil {
		sample.gpu, sample.gpuErr = s.gpuCache.read(s.gpuMemory, true)
	} else {
		sample.gpu, sample.gpuErr = s.gpuReading()
	}
	return sample
}

func (s *Server) canTryVariants(model Model, sample admissionSample) bool {
	return s.cfg.ContextAuto && s.cfg.VRAMAdmission && sample.err == nil && sample.placementError(model) == nil && sample.metricErr == nil &&
		sample.gpuErr == nil && !sample.gpu.SharedUnknown && sample.gpu.SharedMiB < gpuSharedFloorMiB &&
		model.UsableVRAMGiB != nil && model.DeviceVRAMGiB != nil
}

func (s *Server) assess(view Model, sample admissionSample) capacityStatus {
	capacity := capacityFromTiers(view, s.cfg.Models, sample.running, sample.tiers, sample.err, sample.memory, sample.metricErr)
	return s.liveVRAM(capacity, view, sample.running, sample.tiers, sample.gpu, sample.gpuErr)
}

func (p contextPlan) candidates(selected selection, auto bool) []Tier {
	windows := append([]Tier{selected.Tier}, selected.Fallbacks...)
	if selected.Event == eventNone {
		return windows
	}
	if auto {
		windows = p.model.withLargerWindows(windows)
	}
	for i := range windows {
		windows[i].Variants = p.orderVariants(windows[i].Variants)
	}
	return windows
}

// On a cold text request, prefer a measured input-heavy profile only if the
// low estimate and the effective output limit both match. Preserve manifest
// order within each group and leave the shared slices and window order alone.
// The same ordered candidates go through admission before and after a swap.
func (p contextPlan) orderVariants(variants []Tier) []Tier {
	if len(variants) < 2 || !p.outputCapped || p.reserve <= 0 || p.images > 0 {
		return variants
	}
	match := func(v Tier) bool {
		r := v.PreferFor
		return r != nil && p.estimate.Lo >= r.MinPromptTokens && p.reserve <= r.MaxOutputTokens
	}
	var preferred []Tier
	for _, v := range variants {
		if match(v) {
			preferred = append(preferred, v)
		}
	}
	if len(preferred) == 0 {
		return variants
	}
	for _, v := range variants {
		if !match(v) {
			preferred = append(preferred, v)
		}
	}
	return preferred
}

// Keep the active process, including its prompt cache, even if a faster
// placement has become possible. Try cold alternatives in the order the
// caller selected from the manifest. Report the first base window's
// refusal when every candidate fails.
func (s *Server) choosePlacement(model Model, windows []Tier, sample admissionSample) placementChoice {
	loaded := loadedTierOf(model, sample.routerSnapshot)
	evaluate := func(t Tier) placementChoice {
		view := model.viewOf(t)
		return placementChoice{tier: t, view: view, capacity: s.assess(view, sample)}
	}
	var first placementChoice
	for i, window := range windows {
		if loaded != nil && loaded.Name == window.Name {
			return evaluate(*loaded)
		}
		if s.canTryVariants(model, sample) {
			for _, variant := range window.Variants {
				if !variant.Measured {
					continue
				}
				if choice := evaluate(variant); choice.capacity.Available && choice.capacity.Measured {
					return choice
				}
			}
		}
		base := evaluate(window)
		if base.capacity.Available {
			return base
		}
		if i == 0 {
			first = base
		}
	}
	return first
}

// A larger window can move more weights to host memory and use less VRAM.
// Try these only after the usual target and its safe smaller fallbacks.
func (m Model) withLargerWindows(windows []Tier) []Tier {
	ceiling := m.ceilingTier()
	for _, t := range m.tierList() {
		if !t.Experimental && t.Tokens > windows[0].Tokens && t.Tokens <= ceiling.Tokens {
			windows = append(windows, t)
		}
	}
	return windows
}

// Administrative preload and status use the same ordering. Existing models
// keep the ceiling-first policy unless they declare a preferred cold window.
func (s *Server) controlWindows(model Model, snapshot routerSnapshot) []Tier {
	if loaded := loadedTierOf(model, snapshot); loaded != nil {
		return []Tier{*loaded}
	}
	target := model.ceilingTier()
	if s.cfg.ContextAuto && model.PreloadTier != "" {
		if initial, ok := model.tierByName(model.PreloadTier); ok && !initial.Experimental && initial.Tokens <= target.Tokens {
			target = initial
		}
	}
	windows := []Tier{target}
	if !s.cfg.ContextAuto && !s.cfg.VRAMAdmission {
		return windows
	}
	if s.cfg.ContextAuto {
		windows = model.withLargerWindows(windows)
	}
	tiers := model.tierList()
	for i := len(tiers) - 1; i >= 0; i-- {
		if !tiers[i].Experimental && tiers[i].Tokens < target.Tokens {
			windows = append(windows, tiers[i])
		}
	}
	return windows
}

func (s *Server) controlChoice(model Model, sample admissionSample) placementChoice {
	if !model.hasTiers() {
		return placementChoice{view: model, capacity: s.assess(model, sample)}
	}
	return s.choosePlacement(model, s.controlWindows(model, sample.routerSnapshot), sample)
}

// A preload choice is not a ceiling. Clients interpreting an ambiguous
// engine error need the verdict for the requested window, including cases
// where only a larger window fits. Reuse the status sample, without probing
// the device again or publishing any extra model IDs.
func (s *Server) statusChoice(model Model, sample admissionSample) placementChoice {
	choice := s.controlChoice(model, sample)
	if sample.placementError(model) != nil {
		choice.capacity.Available, choice.capacity.Measured = false, false
		choice.capacity.Reason = "upstream_unavailable"
		return choice
	}
	if !s.cfg.ContextAuto || !model.hasTiers() || sample.err != nil {
		return choice
	}
	loaded := loadedTierOf(model, sample.routerSnapshot)
	reasons := make(map[string]string, len(model.Tiers))
	for _, t := range model.Tiers {
		if loaded != nil && loaded.Tokens >= t.Tokens {
			reasons[t.Name] = "available"
			continue
		}
		c := s.choosePlacement(model, []Tier{t}, sample)
		if c.capacity.Available {
			reasons[t.Name] = "available"
		} else {
			reasons[t.Name] = c.capacity.Reason
		}
	}
	choice.capacity.TierReasons = reasons
	return choice
}

func (s *Server) admitPlacement(ctx context.Context, model Model, windows []Tier, snapshot routerSnapshot) (placementChoice, error) {
	if err := snapshot.placementError(model); err != nil {
		return placementChoice{}, err
	}
	loaded := loadedTierOf(model, snapshot)
	cold := loaded == nil || loaded.Name != windows[0].Name
	choice := s.choosePlacement(model, windows, s.admissionReading(snapshot, cold))
	if !choice.capacity.Available || choice.capacity.ModelRunning || len(snapshot.running) == 0 {
		return choice, nil
	}
	if err := s.routerOperation(ctx, http.MethodPost, "/api/models/unload"); err != nil {
		return choice, err
	}
	return s.chooseAfterUnload(ctx, model, windows)
}

// Pass nil windows for an administrative switch. A fresh sample can select
// a more conservative split without another unload or another HTTP request.
func (s *Server) chooseAfterUnload(ctx context.Context, model Model, windows []Tier) (placementChoice, error) {
	snapshot := s.routerSnapshot(ctx)
	if snapshot.err != nil {
		return placementChoice{}, snapshot.err
	}
	if len(snapshot.running) != 0 {
		return placementChoice{}, errors.New("router still reports a loaded model after unload")
	}
	for attempt := 1; ; attempt++ {
		sample := s.admissionReading(snapshot, true)
		var choice placementChoice
		if len(windows) == 0 {
			choice = s.controlChoice(model, sample)
		} else {
			choice = s.choosePlacement(model, windows, sample)
		}
		if choice.capacity.Reason != "insufficient_vram_now" || attempt >= afterUnloadVRAMReads {
			return choice, nil
		}
		select {
		case <-ctx.Done():
			return choice, nil
		case <-time.After(afterUnloadVRAMInterval):
		}
	}
}
