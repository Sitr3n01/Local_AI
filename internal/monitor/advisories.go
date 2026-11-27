package monitor

import (
	"sort"
	"strings"
	"time"
)

// Advisories are conditions on the machine that do not stop anything but make
// the next measurement or load worse than it should be: a screen recorder on
// the video engine, a desktop using more of the card than the edge reserved
// for it (named by the programs holding most of it). Each is a code with numbers; the
// page writes the sentence. A condition must hold for a while before it is
// raised and stay gone for a while before it is cleared, so a spike is not news.

const (
	advisoryVideoEngine = "gpu_video_engine"
	advisoryDesktopVRAM = "desktop_vram_over_reserve"
	advisoryVRAMPaging  = "vram_paging"
	advisoryGPUHot      = "gpu_hot"
	advisoryEdgeStale   = "edge_status_stale"
	advisoryClearAfter  = 10 * time.Second
	videoEngineBusy     = 10.0  // percent of a video engine
	desktopVRAMSlackMiB = 512   // over the edge's reserve before it matters
	desktopHolders      = 3     // programs named in the desktop advisory
	hotspotDangerC      = 95.0  // junction temperature
	edgeTempDangerC     = 85.0  // edge temperature, when there is no hotspot
	edgeStatusStaleMS   = 10000 // the status the page shows is this old
)

type advisory struct {
	Code     string `json:"code"`
	Severity string `json:"severity"`
	Since    string `json:"since"`
	// Process is the image name the advisory is about, when it is about one.
	Process string `json:"process,omitempty"`
	// Value and Limit are the reading and the line it crossed, in the unit
	// the code implies (percent, MiB, °C, ms).
	Value   *float64 `json:"value,omitempty"`
	Limit   *float64 `json:"limit,omitempty"`
	VRAMMiB *float64 `json:"vram_mib,omitempty"`
	// Holders are the programs holding the most of what the advisory is
	// about, largest first.
	Holders []advisoryHolder `json:"holders,omitempty"`
}

type advisoryHolder struct {
	Name    string  `json:"name"`
	VRAMMiB float64 `json:"vram_mib"`
}

type advisoryCandidate struct {
	advisory
	hold time.Duration
}

func (c advisoryCandidate) key() string { return c.Code + "|" + strings.ToLower(c.Process) }

type advisoryState struct {
	advisory
	firstTrue  time.Time
	raised     bool
	firstFalse time.Time
}

type advisoryTracker struct {
	states map[string]*advisoryState
}

// advisoryInputs is what one sample offers the rules.
type advisoryInputs struct {
	sample      hardwareSample
	status      *edgeStatus
	reachable   bool
	statusAgeMS *int64
}

func advisoryCandidates(in advisoryInputs) []advisoryCandidate {
	var out []advisoryCandidate
	for _, process := range in.sample.GPUProcesses {
		if strings.EqualFold(process.Name, modelProcessName) || process.Tool != "" {
			continue
		}
		if process.VideoUtil != nil && *process.VideoUtil >= videoEngineBusy {
			out = append(out, advisoryCandidate{hold: 30 * time.Second, advisory: advisory{
				Code: advisoryVideoEngine, Severity: severityWarn, Process: process.Name,
				Value: ptr(*process.VideoUtil), VRAMMiB: ptr(process.VRAMDedicatedMiB)}})
		}
	}
	if in.status != nil && in.reachable && in.sample.VRAMDedicatedMiB != nil {
		reserveMiB := in.status.Capacity.ReserveVRAMGiB * 1024
		used := *in.sample.VRAMDedicatedMiB
		if in.sample.ModelProcess != nil && in.sample.ModelProcess.VRAMDedicatedMiB != nil {
			used -= *in.sample.ModelProcess.VRAMDedicatedMiB
		}
		if reserveMiB > 0 && used > reserveMiB+desktopVRAMSlackMiB {
			candidate := advisoryCandidate{hold: 30 * time.Second, advisory: advisory{
				Code: advisoryDesktopVRAM, Severity: severityWarn, Value: ptr(used), Limit: ptr(reserveMiB)}}
			for _, process := range in.sample.GPUProcesses {
				if strings.EqualFold(process.Name, modelProcessName) || process.Tool != "" {
					continue
				}
				if len(candidate.Holders) == desktopHolders {
					break
				}
				candidate.Holders = append(candidate.Holders, advisoryHolder{Name: process.Name, VRAMMiB: process.VRAMDedicatedMiB})
			}
			out = append(out, candidate)
		}
	}
	if in.status != nil && in.reachable {
		if in.status.GPUMemory.State == "pressured" {
			candidate := advisoryCandidate{advisory: advisory{Code: advisoryVRAMPaging, Severity: severityDanger}}
			if in.sample.VRAMSharedMiB != nil {
				candidate.Value = ptr(*in.sample.VRAMSharedMiB)
			}
			out = append(out, candidate)
		}
	}
	switch {
	case in.sample.GPUHotspotC != nil && *in.sample.GPUHotspotC >= hotspotDangerC:
		out = append(out, advisoryCandidate{hold: 10 * time.Second, advisory: advisory{
			Code: advisoryGPUHot, Severity: severityDanger, Value: ptr(*in.sample.GPUHotspotC), Limit: ptr(hotspotDangerC)}})
	case in.sample.GPUHotspotC == nil && in.sample.GPUTempC != nil && *in.sample.GPUTempC >= edgeTempDangerC:
		out = append(out, advisoryCandidate{hold: 10 * time.Second, advisory: advisory{
			Code: advisoryGPUHot, Severity: severityDanger, Value: ptr(*in.sample.GPUTempC), Limit: ptr(edgeTempDangerC)}})
	}
	if in.reachable && in.statusAgeMS != nil && *in.statusAgeMS > edgeStatusStaleMS {
		out = append(out, advisoryCandidate{advisory: advisory{
			Code: advisoryEdgeStale, Severity: severityWarn, Value: ptr(float64(*in.statusAgeMS)), Limit: ptr(float64(edgeStatusStaleMS))}})
	}
	return out
}

// update applies one sample's candidates and returns the raised advisories,
// most severe first. add hears each advisory raised or cleared.
func (t *advisoryTracker) update(now time.Time, candidates []advisoryCandidate, add func(timelineEvent)) []advisory {
	if t.states == nil {
		t.states = make(map[string]*advisoryState)
	}
	at := now.UTC().Format(time.RFC3339Nano)
	seen := make(map[string]bool, len(candidates))
	for _, candidate := range candidates {
		key := candidate.key()
		seen[key] = true
		state := t.states[key]
		if state == nil {
			state = &advisoryState{firstTrue: now}
			t.states[key] = state
		}
		since := state.Since
		state.advisory = candidate.advisory
		state.Since = since
		state.firstFalse = time.Time{}
		if !state.raised && now.Sub(state.firstTrue) >= candidate.hold {
			state.raised = true
			state.Since = at
			add(timelineEvent{At: at, Code: eventAdvisoryRaised, Severity: candidate.Severity, Detail: candidate.Code,
				Source: candidate.Process, Value: candidate.Value})
		}
	}
	for key, state := range t.states {
		if seen[key] {
			continue
		}
		if !state.raised {
			delete(t.states, key)
			continue
		}
		if state.firstFalse.IsZero() {
			state.firstFalse = now
			continue
		}
		if now.Sub(state.firstFalse) >= advisoryClearAfter {
			delete(t.states, key)
			add(timelineEvent{At: at, Code: eventAdvisoryCleared, Severity: severityOK, Detail: state.Code, Source: state.Process})
		}
	}
	out := make([]advisory, 0, len(t.states))
	for _, state := range t.states {
		if state.raised {
			out = append(out, state.advisory)
		}
	}
	rank := map[string]int{severityDanger: 0, severityWarn: 1, severityInfo: 2}
	sort.Slice(out, func(i, j int) bool {
		if rank[out[i].Severity] != rank[out[j].Severity] {
			return rank[out[i].Severity] < rank[out[j].Severity]
		}
		if out[i].Code != out[j].Code {
			return out[i].Code < out[j].Code
		}
		return out[i].Process < out[j].Process
	})
	return out
}
