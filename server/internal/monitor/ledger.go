package monitor

import (
	"sort"
	"sync"
	"time"
)

// meteredRequest is the monitor's bounded, source-neutral request feed. GPU
// activity estimates are excluded: they do not establish a request or tokens.
// The source-specific records remain in the snapshot for existing clients.
type meteredRequest struct {
	RuntimeID       string   `json:"runtime_id,omitempty"`
	Tier            string   `json:"tier,omitempty"`
	Variant         string   `json:"variant,omitempty"`
	FirstTextMS     *int64   `json:"first_text_ms,omitempty"`
	DraftN          *int     `json:"draft_n,omitempty"`
	DraftAccepted   *int     `json:"draft_n_accepted,omitempty"`
	SourceID        string   `json:"source_id"`
	SourceLabel     string   `json:"source_label"`
	Via             string   `json:"via"`
	StartedAt       string   `json:"started_at"`
	DurationMS      int64    `json:"duration_ms"`
	Model           string   `json:"model"`
	Route           string   `json:"route,omitempty"`
	Status          *int     `json:"status"`
	Finish          string   `json:"finish,omitempty"`
	PromptTokens    *int64   `json:"prompt_tokens"`
	CachedTokens    *int64   `json:"cached_tokens"`
	OutputTokens    *int64   `json:"output_tokens"`
	PromptTPS       *float64 `json:"prompt_tokens_per_second"`
	DecodeTPS       *float64 `json:"decode_tokens_per_second"`
	TTFTMS          *int64   `json:"ttft_ms"`
	ContextTokens   *int64   `json:"context_tokens"`
	OutputEstimated bool     `json:"output_estimated"`
	// ColdStart is a request that waited for its model to load.
	ColdStart    bool               `json:"cold_start,omitempty"`
	Measurements recordMeasurements `json:"measurements"`
}

const maxMeteredRequests = 64

func count64(value *int) *int64 {
	if value == nil {
		return nil
	}
	n := int64(*value)
	return &n
}

func combineMeasuredRequests(inference *edgeInference, external []externalRecord) []meteredRequest {
	records := make([]meteredRequest, 0, maxMeteredRequests)
	if inference != nil {
		for _, record := range inference.Recent {
			status := record.Status
			records = append(records, meteredRequest{
				SourceID: "cia-edge", SourceLabel: "cia-edge", Via: "edge-response",
				StartedAt: record.StartedAt, DurationMS: record.DurationMS, Model: record.Model,
				Route: record.Route, Status: &status, Finish: record.Finish,
				PromptTokens: count64(record.PromptTokens), CachedTokens: count64(record.CachedTokens),
				OutputTokens: count64(record.OutputTokens), PromptTPS: record.PromptPerSecond,
				DecodeTPS: record.DecodePerSecond, TTFTMS: record.TTFTMS,
				RuntimeID: record.RuntimeID, Tier: record.Tier, Variant: record.Variant, FirstTextMS: record.FirstTextMS,
				DraftN: record.DraftN, DraftAccepted: record.DraftAccepted,
				ContextTokens: count64(record.ContextTokens), OutputEstimated: record.OutputEstimated,
				ColdStart: record.ColdStart, Measurements: record.Measurements,
			})
		}
	}
	for _, record := range external {
		if record.Measured != "server-log" {
			continue
		}
		records = append(records, meteredRequest{
			SourceID: record.SourceID, SourceLabel: record.Label, Via: "server-log",
			StartedAt: record.StartedAt, DurationMS: record.DurationMS, Model: record.Model,
			PromptTokens: record.PromptTokens, CachedTokens: record.CachedTokens,
			OutputTokens: record.OutputTokens, PromptTPS: record.PromptTPS,
			DecodeTPS: record.TokensPerSecond, TTFTMS: record.TTFTMS,
			ContextTokens: record.ContextTokens, Measurements: record.Measurements,
		})
	}
	sort.SliceStable(records, func(i, j int) bool {
		a, _ := time.Parse(time.RFC3339Nano, records[i].StartedAt)
		b, _ := time.Parse(time.RFC3339Nano, records[j].StartedAt)
		return a.After(b)
	})
	if len(records) > maxMeteredRequests {
		records = records[:maxMeteredRequests]
	}
	return records
}

// requestBookLength is how many requests the monitor keeps for a run: the
// edge's own ring holds the last 64, which a busy night overruns.
const requestBookLength = 512

// requestBook accumulates every measured request the monitor has seen, so a
// run can be read and exported after the edge has forgotten its start.
type requestBook struct {
	mu      sync.Mutex
	records []meteredRequest // oldest first
	index   map[string]int
}

func requestKey(record meteredRequest) string {
	return record.SourceID + "|" + record.StartedAt + "|" + record.Model + "|" + record.Route
}

// merge adds the requests of one sample. A request seen before is replaced, so
// a record a server log completes later carries its final numbers.
func (b *requestBook) merge(records []meteredRequest) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.index == nil {
		b.index = make(map[string]int)
	}
	for index := len(records) - 1; index >= 0; index-- {
		record := records[index]
		key := requestKey(record)
		if position, ok := b.index[key]; ok {
			b.records[position] = record
			continue
		}
		b.index[key] = len(b.records)
		b.records = append(b.records, record)
	}
	if len(b.records) > requestBookLength {
		b.records = append([]meteredRequest(nil), b.records[len(b.records)-requestBookLength:]...)
		b.index = make(map[string]int, len(b.records))
		for position, record := range b.records {
			b.index[requestKey(record)] = position
		}
	}
}

// all returns every kept request, newest first.
func (b *requestBook) all() []meteredRequest {
	b.mu.Lock()
	out := append([]meteredRequest(nil), b.records...)
	b.mu.Unlock()
	sort.SliceStable(out, func(i, j int) bool {
		a, _ := time.Parse(time.RFC3339Nano, out[i].StartedAt)
		c, _ := time.Parse(time.RFC3339Nano, out[j].StartedAt)
		return a.After(c)
	})
	return out
}
