package edge

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"time"
)

// Adaptive context tiers (docs/adr/0024, 0027). A model declares several
// context windows ("tiers"); each is its own router process, because a window
// is fixed when llama-server starts. This file decides which tier serves a
// request, drives the reload when the answer is not the one already loaded, and
// turns a prompt that does not fit into the error each route's clients already
// know how to act on.

const (
	contextHeader        = "X-CIA-Context"
	contextTierHeader    = "X-CIA-Context-Tier"
	contextWindowHeader  = "X-CIA-Context-Window"
	contextEventHeader   = "X-CIA-Context-Event"
	contextAuto          = "auto"
	eventNone            = "none"
	eventCold            = "cold"
	eventSwitch          = "switch"
	eventGrow            = "grow"
	eventRetryGrow       = "retry-grow"
	defaultOutputReserve = 4096
	// maxOverflowBody bounds the upstream 400 that is read to tell a context
	// overflow from any other rejection.
	maxOverflowBody = 256 << 10
)

// ---------------------------------------------------------------- the request

// contextRequest is what X-CIA-Context asked for.
type contextRequest struct {
	// Manual is true when the header named a tier of this model; Tier is that
	// tier. Everything else is automatic selection.
	Manual bool
	Tier   Tier
	// Unknown is true when the header named something that is not a tier of this
	// model (or is above its largest): it is served as auto and counted.
	Unknown bool
}

// parseContextRequest reads X-CIA-Context for one model. A missing header,
// "auto" and anything unrecognised all mean automatic selection; only a tier
// name the model really has selects manually. An unrecognised value is flagged
// so the status can say clients are asking for something that is not there.
func parseContextRequest(value string, model Model) contextRequest {
	value = strings.ToLower(strings.TrimSpace(value))
	if value == "" || value == contextAuto {
		return contextRequest{}
	}
	if len(value) > 16 {
		return contextRequest{Unknown: true}
	}
	if tier, ok := model.tierByName(value); ok {
		return contextRequest{Manual: true, Tier: tier}
	}
	return contextRequest{Unknown: true}
}

// ---------------------------------------------------------------- estimation

const (
	// seedBytesPerToken is what a request is assumed to cost until the model's
	// own answers say otherwise.
	seedBytesPerToken = 3.0
	minBytesPerToken  = 2.0
	maxBytesPerToken  = 5.0
	// ratioSmoothing is the weight of the newest observation in the moving
	// average of bytes per token.
	ratioSmoothing = 0.3
	// The central estimate is bracketed so a decision that must not be wrong in
	// one direction can use the bound that is safe in that direction: lo to
	// refuse only what certainly cannot fit, hi to size a tier that certainly
	// can hold the prompt.
	estimateLowFactor  = 0.7
	estimateHighFactor = 1.3
	// coldMargin is the extra room a tier gets when a load is paid for anyway:
	// sizing it to the bare estimate would buy a reload at the next turn.
	coldMargin = 1.25
	// defaultImageTokens is what one image is assumed to cost in prompt tokens
	// when the model's profile states no image_tokens. The edge does not decode
	// images, and encoders differ by an order of magnitude: Gemma 4 spends a
	// fixed 292 tokens per photo, Qwen 4 35B A3B 795 at 1024 px and 1,755 at
	// 1536 px (measured 08/12, the largest size the app sends). 2048 is the
	// worst measured photo, rounded up. Overestimating is not free: a prompt
	// priced above its tier silently buys a reload at a larger window, whereas
	// an underestimate is recovered by the overflow retry with the runtime's
	// real count. A model whose cost is known should state it as image_tokens.
	defaultImageTokens = 2048
)

// promptEstimate is the token cost of a request body before the model sees it.
type promptEstimate struct {
	Mid, Lo, Hi int
}

// ratioEstimator learns, per model, how many body bytes one prompt token costs.
// The edge has no tokenizer and does not invent one: the estimate is bytes over
// a moving average of what the runtime itself reported for earlier requests.
type ratioEstimator struct {
	mu     sync.Mutex
	ratios map[string]float64
}

func newRatioEstimator() *ratioEstimator {
	return &ratioEstimator{ratios: make(map[string]float64)}
}

func (e *ratioEstimator) ratio(model string) float64 {
	e.mu.Lock()
	defer e.mu.Unlock()
	if ratio, ok := e.ratios[model]; ok {
		return ratio
	}
	return seedBytesPerToken
}

func (e *ratioEstimator) estimate(model string, bodyBytes int) promptEstimate {
	return estimateFromRatio(e.ratio(model), bodyBytes)
}

func estimateFromRatio(ratio float64, bodyBytes int) promptEstimate {
	if bodyBytes <= 0 {
		return promptEstimate{}
	}
	ratio = clampRatio(ratio)
	mid := float64(bodyBytes) / ratio
	return promptEstimate{
		Mid: int(math.Ceil(mid)),
		Lo:  int(math.Floor(mid * estimateLowFactor)),
		Hi:  int(math.Ceil(mid * estimateHighFactor)),
	}
}

// learn folds one observation (a body of bodyBytes that the runtime counted as
// tokens prompt tokens) into the model's ratio.
func (e *ratioEstimator) learn(model string, bodyBytes, tokens int) {
	if bodyBytes <= 0 || tokens <= 0 {
		return
	}
	observed := clampRatio(float64(bodyBytes) / float64(tokens))
	e.mu.Lock()
	defer e.mu.Unlock()
	current, ok := e.ratios[model]
	if !ok {
		current = seedBytesPerToken
	}
	e.ratios[model] = clampRatio(current + ratioSmoothing*(observed-current))
}

// plus adds tokens that the ratio does not price (the images) to every bound.
func (p promptEstimate) plus(tokens int) promptEstimate {
	if tokens <= 0 {
		return p
	}
	return promptEstimate{Mid: p.Mid + tokens, Lo: p.Lo + tokens, Hi: p.Hi + tokens}
}

// promptShape splits a request body into the bytes the ratio may price and
// the images it carries. An image travels as a data URL whose base64 is not
// prompt text: priced as text, a 4 MB photo in the history made every turn
// look like a prompt of over a million tokens (2026-12-10). Chat Completions
// parts (image_url) and Responses items or parts (input_image) count; a body
// that is not JSON is priced whole.
func promptShape(body []byte) (textBytes, images int) {
	textBytes = len(body)
	var payload struct {
		Messages []struct {
			Content json.RawMessage `json:"content"`
		} `json:"messages"`
		Input json.RawMessage `json:"input"`
	}
	if json.Unmarshal(body, &payload) != nil {
		return textBytes, 0
	}
	type part struct {
		Type     string          `json:"type"`
		ImageURL json.RawMessage `json:"image_url"`
		Content  json.RawMessage `json:"content"`
	}
	take := func(p part) bool {
		if !isImagePartType(p.Type) {
			return false
		}
		images++
		textBytes -= len(p.ImageURL)
		return true
	}
	parts := func(raw json.RawMessage) {
		var list []part
		if json.Unmarshal(raw, &list) != nil {
			return
		}
		for _, p := range list {
			take(p)
		}
	}
	for _, message := range payload.Messages {
		parts(message.Content)
	}
	var items []part
	if json.Unmarshal(payload.Input, &items) == nil {
		for _, item := range items {
			if !take(item) {
				parts(item.Content)
			}
		}
	}
	if textBytes < 0 {
		textBytes = 0
	}
	return textBytes, images
}

func clampRatio(ratio float64) float64 {
	if math.IsNaN(ratio) || ratio < minBytesPerToken {
		if math.IsNaN(ratio) {
			return seedBytesPerToken
		}
		return minBytesPerToken
	}
	if ratio > maxBytesPerToken {
		return maxBytesPerToken
	}
	return ratio
}

// outputReserve is the completion room a request needs: its own ceiling, capped
// at what the tier allows, or the tier's whole output budget when it states
// none. A model that states no output ceiling at all gets a modest default.
func outputReserve(requested, tierMax int) int {
	reserve := requested
	if reserve <= 0 {
		reserve = tierMax
	}
	if tierMax > 0 && reserve > tierMax {
		reserve = tierMax
	}
	if reserve <= 0 {
		reserve = defaultOutputReserve
	}
	return reserve
}

// ---------------------------------------------------------------- selection

// selectionInput is everything tier selection reads. It is a plain value so the
// decision is a table test and not a server test.
type selectionInput struct {
	Model   Model
	Request contextRequest
	// Auto is the kill switch: false always serves the ceiling tier.
	Auto bool
	// Loaded is the tier of this model that is running now, nil when the model
	// is not loaded. OtherLoaded says another model is.
	Loaded      *Tier
	OtherLoaded bool
	Estimate    promptEstimate
	Reserve     int
}

// overflowFacts describe a prompt that cannot fit the tier it was aimed at.
type overflowFacts struct {
	Prompt int
	Ctx    int
	Tier   string
}

// selection is the tier chosen, why a reload is needed (if it is), the smaller
// tiers worth trying should the chosen one be refused admission, and, instead,
// the overflow when the prompt cannot fit anywhere that selection may go.
type selection struct {
	Tier      Tier
	Event     string
	Ceiling   Tier
	Fallbacks []Tier
	Overflow  *overflowFacts
}

// reloadEvent names what serving target costs given what is loaded.
func reloadEvent(loaded *Tier, otherLoaded bool, target Tier) string {
	if loaded != nil {
		switch {
		case loaded.Name == target.Name && loaded.Key == target.Key:
			return eventNone
		case target.Tokens > loaded.Tokens:
			return eventGrow
		default:
			return eventSwitch
		}
	}
	if otherLoaded {
		return eventSwitch
	}
	return eventCold
}

// selectTier picks the tier that serves a request.
//
// Automatic: a loaded tier is kept for as long as it holds the prompt (it never
// shrinks while loaded); otherwise the smallest tier that holds the estimate
// plus the output reserve, with extra room when a load is paid for anyway, up
// to the ceiling. Manual: "at least this tier", so a larger tier already
// loaded is used as it is, and an experimental tier is reachable only by name.
// With the kill switch off, the ceiling, always.
func selectTier(in selectionInput) selection {
	model := in.Model
	tiers := model.tierList()
	ceiling := model.ceilingTier()
	result := selection{Ceiling: ceiling}

	pick := func(tier Tier) selection {
		result.Tier = tier
		result.Event = reloadEvent(in.Loaded, in.OtherLoaded, tier)
		return result
	}
	if !in.Auto || !model.hasTiers() {
		return pick(ceiling)
	}

	need := in.Estimate.Lo + in.Reserve
	if in.Request.Manual {
		target := in.Request.Tier
		if in.Loaded != nil && in.Loaded.Tokens >= target.Tokens {
			target = *in.Loaded
		}
		result = pick(target)
		if target.Tokens < need {
			result.Overflow = &overflowFacts{Prompt: in.Estimate.Mid, Ctx: target.Tokens, Tier: target.Name}
		}
		return result
	}

	if in.Loaded != nil && in.Loaded.Tokens >= need {
		return pick(*in.Loaded)
	}
	loadedTokens := 0
	if in.Loaded != nil {
		loadedTokens = in.Loaded.Tokens
	}
	want := float64(in.Estimate.Hi + in.Reserve)
	if in.Loaded == nil {
		want *= coldMargin
	}
	floor := int(math.Ceil(want))
	if loadedTokens > floor {
		floor = loadedTokens
	}
	target := ceiling
	for _, tier := range tiers {
		if !tier.Experimental && tier.Tokens >= floor && tier.Tokens <= ceiling.Tokens {
			target = tier
			break
		}
	}
	result = pick(target)
	if ceiling.Tokens < need {
		result.Overflow = &overflowFacts{Prompt: in.Estimate.Mid, Ctx: ceiling.Tokens, Tier: ceiling.Name}
		return result
	}
	// Smaller tiers that still hold the prompt, largest first, for the case
	// where the chosen tier is refused admission.
	fits := in.Estimate.Hi + in.Reserve
	if loadedTokens > fits {
		fits = loadedTokens
	}
	for index := len(tiers) - 1; index >= 0; index-- {
		tier := tiers[index]
		if tier.Experimental || tier.Tokens >= target.Tokens || tier.Tokens < fits {
			continue
		}
		result.Fallbacks = append(result.Fallbacks, tier)
	}
	return result
}

// growAfterOverflow picks the tier a request that overflowed should be retried
// on: the smallest tier that holds the prompt the runtime actually counted plus
// the output reserve, no larger than the ceiling and larger than the one that
// just refused it. There is none when the prompt does not fit anywhere
// automatic selection may go.
func growAfterOverflow(model Model, current Tier, prompt, reserve int) (Tier, bool) {
	ceiling := model.ceilingTier()
	for _, tier := range model.tierList() {
		if tier.Experimental || tier.Tokens <= current.Tokens || tier.Tokens > ceiling.Tokens {
			continue
		}
		if tier.Tokens >= prompt+reserve {
			return tier, true
		}
	}
	return Tier{}, false
}

// ---------------------------------------------------------------- admission

// contextPlan is what one request brings to tier selection.
type contextPlan struct {
	model     Model
	request   contextRequest
	estimate  promptEstimate
	reserve   int
	bodyBytes int
	// images is how many images the body carries: their bytes are not priced
	// as text, and a request with any teaches the ratio nothing.
	images int
	stream bool
}

// contextState follows one admitted request through its tier: which tier
// serves it, the event that put it there and what a retry may still do.
type contextState struct {
	model   Model
	view    Model
	tier    Tier
	event   string
	auto    bool
	reserve int
	retried bool

	capacity  capacityStatus
	bodyBytes int
	images    int
	stream    bool
	// endReload closes the gate's reloading mark; calling it twice is safe.
	endReload func()
	reloadAt  time.Time
	reason    string
}

type admitOutcome struct {
	state    *contextState
	overflow *overflowFacts
	// refusal is the capacity verdict of the tier selection aimed at, set when
	// no candidate tier could be admitted.
	refusal *capacityStatus
	// err is an unload that could not be verified.
	err error
}

// loadedTierOf reads the tier of model that the router has running.
func loadedTierOf(model Model, snapshot routerSnapshot) *Tier {
	name, ok := snapshot.tiers[model.ID]
	if !ok {
		return nil
	}
	if tier, found := model.tierByName(name); found {
		return &tier
	}
	if _, running := snapshot.running[model.ID]; running {
		// Running under a window the manifest does not name: treat it as the
		// ceiling, which is what the model-level fields describe.
		tier := model.ceilingTier()
		return &tier
	}
	return nil
}

// admitContext selects the tier for a request and admits it: capacity is
// checked before anything is unloaded, using the memory the outgoing tier
// releases, and only then is the outgoing process stopped. It runs while the
// request holds the inference slot.
func (s *Server) admitContext(ctx context.Context, plan contextPlan) admitOutcome {
	snapshot := s.routerSnapshot(ctx)
	loaded := loadedTierOf(plan.model, snapshot)
	otherLoaded := false
	for id := range snapshot.running {
		if id != plan.model.ID {
			otherLoaded = true
		}
	}
	selected := selectTier(selectionInput{
		Model: plan.model, Request: plan.request, Auto: s.cfg.ContextAuto,
		Loaded: loaded, OtherLoaded: otherLoaded,
		Estimate: plan.estimate, Reserve: plan.reserve,
	})
	if selected.Overflow != nil {
		return admitOutcome{overflow: selected.Overflow}
	}
	candidates := append([]Tier{selected.Tier}, selected.Fallbacks...)
	var refusal *capacityStatus
	for _, candidate := range candidates {
		view := plan.model.viewOf(candidate)
		capacity, err := s.prepareInferenceCapacity(ctx, view)
		if err != nil {
			return admitOutcome{err: err}
		}
		if !capacity.Available {
			if refusal == nil {
				first := capacity
				refusal = &first
			}
			continue
		}
		event := selected.Event
		if candidate.Key != selected.Tier.Key {
			event = reloadEvent(loaded, otherLoaded, candidate)
		}
		return admitOutcome{state: &contextState{
			model: plan.model, view: view, tier: candidate, event: event,
			auto:    s.cfg.ContextAuto && !plan.request.Manual && plan.model.hasTiers(),
			reserve: plan.reserve, capacity: capacity, bodyBytes: plan.bodyBytes, images: plan.images, stream: plan.stream,
			endReload: func() {},
		}}
	}
	return admitOutcome{refusal: refusal}
}

// startReload marks the reload the gate's status reports and, for a model with
// tiers, performs it: llama-swap starts a process when its health endpoint is
// asked for, which loads the tier inside the slot the request already holds
// instead of leaving the load to be discovered as a slow first token. A model
// without tiers loads as it always did, on its first forwarded byte; for a
// streamed request the mark is closed when the router's response headers arrive,
// and a buffered one is not marked at all.
func (s *Server) startReload(ctx context.Context, state *contextState) error {
	if state.event == eventNone {
		return nil
	}
	if !state.model.hasTiers() && !state.stream {
		// A model without tiers loads on its first forwarded byte, and a buffered
		// answer reaches the edge only when it is complete: a mark opened now
		// would stay up for the whole generation and say "loading" long after
		// the model was ready.
		return nil
	}
	state.reason = state.event
	state.reloadAt = time.Now()
	end := s.gate.beginReload(state.model.ID, state.tier.Name, state.event)
	var once sync.Once
	state.endReload = func() {
		once.Do(func() {
			end()
			s.metrics.recordContextReload(state.reason, state.tier.Name, time.Since(state.reloadAt))
		})
	}
	if !state.model.hasTiers() {
		return nil
	}
	err := s.routerOperation(ctx, http.MethodGet, "/upstream/"+url.PathEscape(state.tier.Key)+"/health")
	state.endReload()
	if err != nil {
		return err
	}
	return nil
}

// setContextHeaders publishes the tier that serves the request.
func setContextHeaders(w http.ResponseWriter, tier Tier, event string) {
	if tier.Name != "" {
		w.Header().Set(contextTierHeader, tier.Name)
	}
	if tier.Tokens > 0 {
		w.Header().Set(contextWindowHeader, fmt.Sprintf("%d", tier.Tokens))
	}
	w.Header().Set(contextEventHeader, event)
}

// retryAfterOverflow decides whether a request the runtime refused for length
// can be retried on a larger tier, and if so performs the reload and returns
// the body to send. It is called at most once per request and only for
// automatic selection; a manual request, the kill switch and a request that
// already grew get their overflow error unchanged.
func (s *Server) retryAfterOverflow(ctx context.Context, w http.ResponseWriter, state *contextState, body []byte, info overflowInfo) ([]byte, bool) {
	if state == nil || !state.auto || state.retried {
		return nil, false
	}
	prompt := info.Prompt
	if prompt <= 0 {
		return nil, false
	}
	next, ok := growAfterOverflow(state.model, state.tier, prompt, state.reserve)
	if !ok {
		return nil, false
	}
	state.retried = true
	view := state.model.viewOf(next)
	capacity, err := s.prepareInferenceCapacity(ctx, view)
	if err != nil || !capacity.Available {
		return nil, false
	}
	state.view, state.tier, state.event, state.capacity = view, next, eventRetryGrow, capacity
	state.endReload = func() {}
	if err := s.startReload(ctx, state); err != nil {
		return nil, false
	}
	s.metrics.contextRetries.Add(1)
	setContextHeaders(w, next, eventRetryGrow)
	rewritten, err := withRouterKey(body, state.view, state.model.ID)
	if err != nil {
		return nil, false
	}
	return rewritten, true
}

// withRouterKey points the body at the tier's router process. A model served
// under its own ID (no tiers) is returned untouched, byte for byte.
func withRouterKey(body []byte, view Model, modelID string) ([]byte, error) {
	if view.RouterKey == "" || view.RouterKey == modelID {
		return body, nil
	}
	var payload map[string]json.RawMessage
	if err := json.Unmarshal(body, &payload); err != nil || payload == nil {
		return nil, errors.New("request body is not a JSON object")
	}
	encoded, err := json.Marshal(view.RouterKey)
	if err != nil {
		return nil, err
	}
	payload["model"] = encoded
	return json.Marshal(payload)
}

// ---------------------------------------------------------------- overflow

// overflowInfo is the prompt and window sizes of a context overflow, from the
// runtime's own error when it carried them.
type overflowInfo struct {
	Prompt int
	Ctx    int
}

// parseUpstreamOverflow recognises llama-server's refusal of a prompt that does
// not fit: a 400 whose error is of type exceed_context_size_error and carries
// n_prompt_tokens and n_ctx. Anything else is not an overflow.
func parseUpstreamOverflow(raw []byte) (overflowInfo, bool) {
	var payload struct {
		Error struct {
			Type    string   `json:"type"`
			NPrompt *float64 `json:"n_prompt_tokens"`
			NCtx    *float64 `json:"n_ctx"`
		} `json:"error"`
	}
	if json.Unmarshal(raw, &payload) != nil {
		return overflowInfo{}, false
	}
	typed := payload.Error.Type == "exceed_context_size_error"
	counted := payload.Error.NPrompt != nil && payload.Error.NCtx != nil
	if !typed && !counted {
		return overflowInfo{}, false
	}
	info := overflowInfo{}
	if payload.Error.NPrompt != nil && *payload.Error.NPrompt > 0 && *payload.Error.NPrompt < 1<<31 {
		info.Prompt = int(*payload.Error.NPrompt)
	}
	if payload.Error.NCtx != nil && *payload.Error.NCtx > 0 && *payload.Error.NCtx < 1<<31 {
		info.Ctx = int(*payload.Error.NCtx)
	}
	return info, true
}

// overflowFromFacts turns the edge's own estimate into the same shape.
func overflowFromFacts(facts overflowFacts) overflowInfo {
	return overflowInfo{Prompt: facts.Prompt, Ctx: facts.Ctx}
}

// writeOverflowOpenAI answers a prompt that does not fit on the OpenAI-shaped
// routes: a 400 with code context_length_exceeded and the sizes a client needs
// to trim to, before any byte of a stream.
func (s *Server) writeOverflowOpenAI(w http.ResponseWriter, info overflowInfo, tier string) {
	s.metrics.contextOverflows.Add(1)
	message := fmt.Sprintf("O prompt tem %d tokens; a janela de contexto aceita %d.", info.Prompt, info.Ctx)
	if tier != "" {
		message = fmt.Sprintf("O prompt tem %d tokens; o degrau %s aceita %d.", info.Prompt, tier, info.Ctx)
	}
	detail := map[string]any{
		"message":         message,
		"type":            "invalid_request_error",
		"code":            "context_length_exceeded",
		"n_prompt_tokens": info.Prompt,
		"n_ctx":           info.Ctx,
	}
	if tier != "" {
		detail["tier"] = tier
	}
	writeJSONResponse(w, http.StatusBadRequest, map[string]any{"error": detail})
}

// writeOverflowAnthropic answers the same condition on /v1/messages with the
// message Claude's clients recognise and compact on.
func (s *Server) writeOverflowAnthropic(w http.ResponseWriter, info overflowInfo) {
	s.metrics.contextOverflows.Add(1)
	s.writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error",
		fmt.Sprintf("prompt is too long: %d tokens > %d maximum", info.Prompt, info.Ctx))
}

// overflowResolution is what interceptOverflow does with a rejected response.
type overflowResolution struct {
	response *http.Response
	// handled is true when the client has been answered already.
	handled bool
}

// interceptOverflow looks at an upstream 400 before a single byte reaches the
// client. A prompt that does not fit is refused by the runtime before prefill,
// so with streaming too the 400 comes ahead of the first event. When the
// request may grow it is retried once on a larger tier; otherwise the overflow
// is answered in the route's own format. Every other response, including other
// 400s, goes on unchanged.
func (s *Server) interceptOverflow(
	ctx context.Context, w http.ResponseWriter, response *http.Response, state *contextState, body []byte,
	resend func(body []byte) (*http.Response, error), reject func(info overflowInfo),
) (overflowResolution, error) {
	for round := 0; ; round++ {
		contentType := strings.ToLower(response.Header.Get("Content-Type"))
		if response.StatusCode != http.StatusBadRequest || strings.HasPrefix(contentType, "text/event-stream") {
			return overflowResolution{response: response}, nil
		}
		raw, err := io.ReadAll(io.LimitReader(response.Body, maxOverflowBody+1))
		if err != nil {
			_ = response.Body.Close()
			return overflowResolution{}, err
		}
		info, overflow := parseUpstreamOverflow(raw)
		if len(raw) > maxOverflowBody || !overflow {
			// Not an overflow: what was read is put back in front of what was
			// not, so the client sees the rejection exactly as it was sent.
			response.Body = &replayBody{Reader: io.MultiReader(bytes.NewReader(raw), response.Body), closer: response.Body}
			return overflowResolution{response: response}, nil
		}
		_ = response.Body.Close()
		if state != nil && state.images == 0 && info.Prompt > 0 {
			s.estimator.learn(state.model.ID, len(body), info.Prompt)
		}
		if round == 0 {
			if retryBody, ok := s.retryAfterOverflow(ctx, w, state, body, info); ok {
				next, err := resend(retryBody)
				if err != nil {
					return overflowResolution{}, err
				}
				response, body = next, retryBody
				continue
			}
		}
		if info.Ctx <= 0 && state != nil {
			info.Ctx = state.tier.Tokens
		}
		reject(info)
		return overflowResolution{handled: true}, nil
	}
}

// postUpstream sends one request to the router. The body already names the
// router key the request is for.
func (s *Server) postUpstream(ctx context.Context, path string, body []byte, accept, requestID string) (*http.Response, error) {
	target := *s.upstream
	target.Path = path
	request, err := http.NewRequestWithContext(ctx, http.MethodPost, target.String(), bytes.NewReader(body))
	if err != nil {
		return nil, err
	}
	request.Header.Set("Content-Type", "application/json")
	request.Header.Set("Accept", accept)
	request.Header.Set("X-Request-Id", requestID)
	request.Header.Set("User-Agent", "cia-edge/"+s.cfg.Version)
	if s.cfg.RouterToken != "" {
		request.Header.Set("Authorization", "Bearer "+s.cfg.RouterToken)
	}
	return s.client.Do(request)
}

// learnFromTrack folds the runtime's own prompt-token count for an answered
// request into the model's bytes-per-token ratio. A request with images is
// left out: its count holds the images' tokens, which no byte of text paid for.
func (s *Server) learnFromTrack(track *inferenceTrack, plan contextPlan) {
	if track == nil || plan.images > 0 {
		return
	}
	if tokens := track.promptTokens(); tokens != nil {
		s.estimator.learn(plan.model.ID, plan.bodyBytes, *tokens)
	}
}

// planContext gathers what tier selection reads for one request. The estimate
// is the text of the body the runtime will be sent, over the model's learned
// bytes per token, plus the model's image allowance per image; the reserve is
// the completion room the request needs.
func (s *Server) planContext(r *http.Request, model Model, body []byte, maxTokens int, stream bool) contextPlan {
	request := parseContextRequest(r.Header.Get(contextHeader), model)
	if request.Unknown {
		s.metrics.contextUnknownRequests.Add(1)
	}
	textBytes, images := promptShape(body)
	return contextPlan{
		model:     model,
		request:   request,
		estimate:  s.estimator.estimate(model.ID, textBytes).plus(images * model.imageTokens()),
		reserve:   outputReserve(maxTokens, model.maxOutputTokens()),
		bodyBytes: len(body),
		images:    images,
		stream:    stream,
	}
}

// overflowBeforeQueue refuses a prompt that cannot fit even the ceiling tier
// before it waits in the queue for a slot, when that can be known without
// asking the router. It is limited to automatic selection on a model whose
// largest tier is the ceiling: a manual request may be served by a larger tier
// already loaded, and so may any request when an experimental tier above the
// ceiling is the one running, and both are decided inside the slot instead.
func (s *Server) overflowBeforeQueue(plan contextPlan) *overflowFacts {
	if !s.cfg.ContextAuto || !plan.model.hasTiers() || plan.request.Manual {
		return nil
	}
	tiers := plan.model.tierList()
	ceiling := plan.model.ceilingTier()
	if tiers[len(tiers)-1].Tokens > ceiling.Tokens {
		return nil
	}
	selected := selectTier(selectionInput{
		Model: plan.model, Request: plan.request, Auto: true,
		Estimate: plan.estimate, Reserve: plan.reserve,
	})
	return selected.Overflow
}

// rejectAdmission answers the outcome of admitContext when it is not an
// admission. It reports whether it wrote a response.
func (s *Server) rejectAdmission(w http.ResponseWriter, outcome admitOutcome, anthropic bool) bool {
	switch {
	case outcome.err != nil:
		s.metrics.upstreamFailures.Add(1)
		if anthropic {
			s.writeAnthropicError(w, http.StatusServiceUnavailable, "api_error", "local model unload could not be verified")
		} else {
			s.writeError(w, http.StatusServiceUnavailable, "upstream_unavailable", "local model unload could not be verified", "model")
		}
		return true
	case outcome.overflow != nil:
		if anthropic {
			s.writeOverflowAnthropic(w, overflowFromFacts(*outcome.overflow))
		} else {
			s.writeOverflowOpenAI(w, overflowFromFacts(*outcome.overflow), outcome.overflow.Tier)
		}
		return true
	case outcome.refusal != nil:
		if anthropic {
			// 400, not 503. Claude Desktop's agent retries a 5xx ten times and
			// shows only "Solicitação falhou"; memory does not free itself in
			// seconds, and an invalid_request_error shows the explanation at once.
			s.writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", s.refusalText(*outcome.refusal))
		} else {
			s.writeError(w, http.StatusServiceUnavailable, "insufficient_capacity", s.refusalText(*outcome.refusal), "model")
		}
		return true
	}
	return outcome.state == nil
}

// replayBody puts the bytes already read from a response back in front of the
// rest of it, and closes the original body.
type replayBody struct {
	io.Reader
	closer io.Closer
}

func (b *replayBody) Close() error { return b.closer.Close() }
