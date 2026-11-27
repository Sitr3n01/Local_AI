package monitor

import (
	"sync"
	"time"
)

// loadProgress describes a model on its way in or out, from what the machine
// shows: the router says a model is starting, the operation says what was
// asked, and the model's process says how much of the card it already holds.
// The manifest's measured peak, less the reserve the edge adds to it, is where
// that number is headed.
type loadProgress struct {
	Model string `json:"model"`
	// Stage is "unloading" while the model being replaced is still held, and
	// "loading" from then on.
	Stage     string `json:"stage"`
	Replaces  string `json:"replaces,omitempty"`
	StartedAt string `json:"started_at,omitempty"`
	ElapsedMS int64  `json:"elapsed_ms"`
	// TypicalMS is the median of this model's last loads, when there were any.
	TypicalMS *int64 `json:"typical_ms,omitempty"`
	Samples   int    `json:"samples"`

	VRAMMiB        *float64 `json:"vram_mib,omitempty"`
	VRAMTargetMiB  *float64 `json:"vram_target_mib,omitempty"`
	RAMBytes       *float64 `json:"ram_bytes,omitempty"`
	RAMTargetBytes *float64 `json:"ram_target_bytes,omitempty"`
	ArtifactBytes  *int64   `json:"artifact_bytes,omitempty"`
	// Ratio is the furthest of the memory fractions, held below one until the
	// router reports the model ready. Absent when nothing could be measured.
	Ratio *float64 `json:"ratio,omitempty"`
}

const (
	stageUnloading = "unloading"
	stageLoading   = "loading"
	maxLoadRatio   = 0.99
)

func describeLoad(now time.Time, status *edgeStatus, sample hardwareSample, running *operationView,
	since func(string) (time.Time, bool), stats map[string]loadStat) *loadProgress {
	if status == nil {
		return nil
	}
	var progress *loadProgress
	var startedAt time.Time
	if model := startingModel(status); model != "" {
		progress = &loadProgress{Model: model, Stage: stageLoading}
		if started, ok := since(model); ok {
			startedAt = started
		}
		if running != nil && running.Action == actionSwitch && running.Model == model {
			progress.Replaces = running.Replaces
		}
	} else if running != nil && running.State == stateRunning {
		switch running.Action {
		case actionSwitch:
			if status.ActiveModel == running.Model {
				// Loaded; the operation is only finishing its reply.
				return nil
			}
			progress = &loadProgress{Model: running.Model, Replaces: running.Replaces, Stage: stageLoading}
			if status.ActiveModel != "" {
				progress.Stage = stageUnloading
			}
		case actionUnload:
			progress = &loadProgress{Model: running.Model, Stage: stageUnloading}
		default:
			return nil
		}
		if confirmed, err := time.Parse(time.RFC3339Nano, running.ConfirmedAt); err == nil {
			startedAt = confirmed
		}
	} else {
		return nil
	}

	if !startedAt.IsZero() {
		progress.StartedAt = startedAt.UTC().Format(time.RFC3339Nano)
		if elapsed := now.Sub(startedAt).Milliseconds(); elapsed > 0 {
			progress.ElapsedMS = elapsed
		}
	}
	if stat, ok := stats[progress.Model]; ok && stat.Count > 0 {
		typical := stat.MedianMS
		progress.TypicalMS = &typical
		progress.Samples = stat.Count
	}
	if progress.Stage != stageLoading {
		return progress
	}

	entry := modelStatusByID(status, progress.Model)
	if entry == nil {
		return progress
	}
	progress.ArtifactBytes = entry.Artifact.Bytes
	capacity := entry.Capacity
	if capacity.RequiredVRAMGiB != nil {
		if target := (*capacity.RequiredVRAMGiB - capacity.ReserveVRAMGiB) * 1024; target > 0 {
			progress.VRAMTargetMiB = ptr(target)
		}
	}
	if capacity.RequiredPhysicalGiB != nil && entry.Profile.MoEOffload != nil {
		// Only a model that keeps weights in system RAM grows there while it
		// loads; a model held on the card maps its file and barely moves RAM.
		if target := (*capacity.RequiredPhysicalGiB - capacity.ReservePhysicalGiB) * 1024 * 1024 * 1024; target > 0 {
			progress.RAMTargetBytes = ptr(target)
		}
	}
	if process := sample.ModelProcess; process != nil {
		progress.VRAMMiB = process.VRAMDedicatedMiB
		if progress.RAMTargetBytes != nil {
			progress.RAMBytes = ptr(process.PrivateBytes)
		}
	}
	ratio := -1.0
	if progress.VRAMMiB != nil && progress.VRAMTargetMiB != nil {
		ratio = *progress.VRAMMiB / *progress.VRAMTargetMiB
	}
	if progress.RAMBytes != nil && progress.RAMTargetBytes != nil {
		if fraction := *progress.RAMBytes / *progress.RAMTargetBytes; fraction > ratio {
			ratio = fraction
		}
	}
	if ratio >= 0 {
		if ratio > maxLoadRatio {
			ratio = maxLoadRatio
		}
		progress.Ratio = ptr(ratio)
	}
	return progress
}

func modelStatusByID(status *edgeStatus, id string) *edgeModelStatus {
	for index := range status.ModelStatuses {
		if status.ModelStatuses[index].ID == id {
			return &status.ModelStatuses[index]
		}
	}
	return nil
}

// The long history: an hour at ten-second resolution, the mean and the peak of
// each series over every ten samples. The snapshot keeps two minutes at full
// resolution; this is what a night's run is read from.

const (
	longEvery  = 10 // samples per point
	longLength = 360
)

type longPoint struct {
	Avg *float64 `json:"avg"`
	Max *float64 `json:"max"`
}

type longSeries struct {
	points [longLength]longPoint
	next   int
	filled int
	sum    float64
	count  int
	max    float64
}

func (s *longSeries) add(value *float64) {
	if value == nil {
		return
	}
	if s.count == 0 || *value > s.max {
		s.max = *value
	}
	s.sum += *value
	s.count++
}

func (s *longSeries) flush() {
	point := longPoint{}
	if s.count > 0 {
		point.Avg = ptr(s.sum / float64(s.count))
		point.Max = ptr(s.max)
	}
	s.points[s.next] = point
	s.next = (s.next + 1) % longLength
	if s.filled < longLength {
		s.filled++
	}
	s.sum, s.count, s.max = 0, 0, 0
}

func (s *longSeries) ordered() (avg, max []*float64) {
	avg = make([]*float64, 0, s.filled)
	max = make([]*float64, 0, s.filled)
	start := (s.next - s.filled + longLength) % longLength
	for index := 0; index < s.filled; index++ {
		point := s.points[(start+index)%longLength]
		avg = append(avg, point.Avg)
		max = append(max, point.Max)
	}
	return avg, max
}

var longSeriesNames = []string{
	"tokens_per_second", "gpu_util", "vram_dedicated_mib", "vram_shared_mib", "cpu_util",
	"ram_used_bytes", "commit_used_bytes", "disk_bytes_per_second", "power_w", "gpu_temp_c",
}

type longHistory struct {
	mu     sync.Mutex
	ticks  int
	lastAt time.Time
	series map[string]*longSeries
}

func (h *longHistory) add(now time.Time, values map[string]*float64) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.series == nil {
		h.series = make(map[string]*longSeries, len(longSeriesNames))
		for _, name := range longSeriesNames {
			h.series[name] = &longSeries{}
		}
	}
	for _, name := range longSeriesNames {
		h.series[name].add(values[name])
	}
	h.ticks++
	if h.ticks%longEvery == 0 {
		for _, name := range longSeriesNames {
			h.series[name].flush()
		}
		h.lastAt = now
	}
}

type longSeriesView struct {
	Avg []*float64 `json:"avg"`
	Max []*float64 `json:"max"`
}

type longHistoryView struct {
	IntervalMS int64                     `json:"interval_ms"`
	LastAt     string                    `json:"last_at,omitempty"`
	Series     map[string]longSeriesView `json:"series"`
}

func (h *longHistory) view() longHistoryView {
	h.mu.Lock()
	defer h.mu.Unlock()
	out := longHistoryView{IntervalMS: (longEvery * sampleInterval).Milliseconds(), Series: map[string]longSeriesView{}}
	if !h.lastAt.IsZero() {
		out.LastAt = h.lastAt.UTC().Format(time.RFC3339Nano)
	}
	for _, name := range longSeriesNames {
		series := h.series[name]
		if series == nil {
			out.Series[name] = longSeriesView{Avg: []*float64{}, Max: []*float64{}}
			continue
		}
		avg, max := series.ordered()
		out.Series[name] = longSeriesView{Avg: avg, Max: max}
	}
	return out
}
