package edge

import (
	"encoding/json"
	"math"
	"net/http"
	"strconv"
	"strings"
)

// Request shaping (docs/adr/0027, CONTRATO-PERFIS.md in IA_SH_2). Before a
// request reaches the runtime the edge can fill in the sampling the client did
// not send, from the model's own card, and translate "thinking" and "effort"
// into what the model's chat template actually reads. Which of the client's
// values and the preset's values wins is the client's choice, per request, in
// X-CIA-Sampling; nothing here ever refuses a request for a bad sampling value.

const (
	samplingHeaderName    = "X-CIA-Sampling"
	modeHeaderName        = "X-CIA-Mode"
	samplingAppliedHeader = "X-CIA-Sampling-Applied"
	// maxSamplingHeaderBytes is the longest X-CIA-Sampling line honoured; a
	// longer one is ignored whole.
	maxSamplingHeaderBytes = 512

	applyFill     = "fill"
	applyOverride = "override"
	applyNone     = "none"

	modeChat  = "chat"
	modeAgent = "agent"

	routeChat      = "chat"
	routeResponses = "responses"
	routeAnthropic = "anthropic"

	sourceHeader = "header"
	sourceBody   = "body"
	sourcePreset = "preset"

	// effortNative marks an effort the client already wrote in the template's own
	// terms (its chat_template_kwargs key or a reasoning budget). It is not a
	// level and is never translated; it only stands for "the client chose".
	effortNative = "native"
)

// samplingFieldNames is the order the six sampling fields are reported in.
var samplingFieldNames = []string{"temperature", "top_p", "top_k", "min_p", "presence_penalty", "repeat_penalty"}

func validApplyMode(value string) bool {
	return value == applyFill || value == applyOverride || value == applyNone
}

func validMode(value string) bool { return value == modeChat || value == modeAgent }

// fieldInRange is the contract's table of valid ranges. A value outside it is
// dropped, never answered with a 400.
func fieldInRange(name string, value float64) bool {
	if math.IsNaN(value) || math.IsInf(value, 0) {
		return false
	}
	switch name {
	case "temperature":
		return value >= 0 && value <= 2
	case "top_p":
		return value > 0 && value <= 1
	case "top_k":
		return value >= 0 && value <= 200 && value == math.Trunc(value)
	case "min_p":
		return value >= 0 && value <= 1
	case "presence_penalty":
		return value >= -2 && value <= 2
	case "repeat_penalty":
		return value >= 0.5 && value <= 2
	}
	return false
}

// values flattens a set into the fields it states.
func (s SamplingSet) values() map[string]float64 {
	values := make(map[string]float64, 6)
	if s.Temperature != nil {
		values["temperature"] = *s.Temperature
	}
	if s.TopP != nil {
		values["top_p"] = *s.TopP
	}
	if s.TopK != nil {
		values["top_k"] = float64(*s.TopK)
	}
	if s.MinP != nil {
		values["min_p"] = *s.MinP
	}
	if s.PresencePenalty != nil {
		values["presence_penalty"] = *s.PresencePenalty
	}
	if s.RepeatPenalty != nil {
		values["repeat_penalty"] = *s.RepeatPenalty
	}
	return values
}

// ---------------------------------------------------------------- the header

// samplingRequest is a parsed X-CIA-Sampling line.
type samplingRequest struct {
	Present       bool
	Mode          string
	Apply         string
	ApplyExplicit bool
	Fields        map[string]float64
	Thinking      string
	Effort        string
	MaxTokens     int
}

// parseSamplingHeader reads "v=1, mode=agent, apply=override, effort=medium,
// temperature=0.6". Unknown keys are ignored. Without v=1, or beyond 512
// bytes, the whole line is ignored. A known key with a value that is out of
// range or malformed is dropped and counted, which is what the second result
// is. The value is never logged: this function has no logger.
func parseSamplingHeader(value string) (samplingRequest, int) {
	if value == "" || len(value) > maxSamplingHeaderBytes {
		return samplingRequest{}, 0
	}
	pairs := make(map[string]string)
	versioned := false
	for _, part := range strings.Split(value, ",") {
		key, raw, found := strings.Cut(part, "=")
		if !found {
			continue
		}
		key = strings.ToLower(strings.TrimSpace(key))
		raw = strings.TrimSpace(raw)
		if key == "" {
			continue
		}
		if _, repeated := pairs[key]; repeated {
			continue
		}
		pairs[key] = raw
		if key == "v" && raw == "1" {
			versioned = true
		}
	}
	if !versioned {
		return samplingRequest{}, 0
	}
	request := samplingRequest{Present: true, Apply: applyFill, Fields: make(map[string]float64)}
	dropped := 0
	for key, raw := range pairs {
		lowered := strings.ToLower(raw)
		switch key {
		case "mode":
			if validMode(lowered) {
				request.Mode = lowered
			} else {
				dropped++
			}
		case "apply":
			if validApplyMode(lowered) {
				request.Apply, request.ApplyExplicit = lowered, true
			} else {
				dropped++
			}
		case "thinking":
			if lowered == "on" || lowered == "off" {
				request.Thinking = lowered
			} else {
				dropped++
			}
		case "effort":
			if effortRank(lowered) >= 0 {
				request.Effort = lowered
			} else {
				dropped++
			}
		case "max_tokens":
			if number, ok := parseHeaderInteger(raw); ok && number >= 1 {
				request.MaxTokens = number
			} else {
				dropped++
			}
		case "temperature", "top_p", "top_k", "min_p", "presence_penalty", "repeat_penalty":
			number, ok := parseHeaderNumber(raw)
			if key == "top_k" && ok && number != math.Trunc(number) {
				ok = false
			}
			if ok && fieldInRange(key, number) {
				request.Fields[key] = number
			} else {
				dropped++
			}
		}
	}
	return request, dropped
}

// parseHeaderNumber accepts plain decimal numbers only: no hex, no infinities,
// no digit separators, nothing ParseFloat would read as something else.
func parseHeaderNumber(raw string) (float64, bool) {
	if raw == "" || len(raw) > 24 {
		return 0, false
	}
	for index := 0; index < len(raw); index++ {
		switch character := raw[index]; {
		case character >= '0' && character <= '9', character == '.', character == '-', character == '+', character == 'e', character == 'E':
		default:
			return 0, false
		}
	}
	number, err := strconv.ParseFloat(raw, 64)
	if err != nil || math.IsNaN(number) || math.IsInf(number, 0) {
		return 0, false
	}
	return number, true
}

func parseHeaderInteger(raw string) (int, bool) {
	if raw == "" || len(raw) > 10 {
		return 0, false
	}
	for index := 0; index < len(raw); index++ {
		if raw[index] < '0' || raw[index] > '9' {
			return 0, false
		}
	}
	number, err := strconv.Atoi(raw)
	return number, err == nil
}

// ---------------------------------------------------------------- the shaper

// anthropicIntent is what a /v1/messages body said about reasoning. The
// canonical chat body the edge forwards no longer carries it, so it is read
// from the original request.
type anthropicIntent struct {
	// Present is true when the body had a thinking or an output_config field at
	// all. Without it the client did not ask for reasoning either way, and a
	// header or preset must not turn it on.
	Present  bool
	Thinking string
	Effort   string
}

// shapeInput is one request to shape.
type shapeInput struct {
	Route    string
	Body     []byte
	Model    Model
	Header   samplingRequest
	ModeHint string // X-CIA-Mode
	Policy   string // apply mode from the per-client policy, "" for none
	// MaxOutput is the model's output ceiling, which every tier shares.
	MaxOutput int
	HasTools  bool
	Intent    anthropicIntent
}

// shapeResult is the shaped request and what was done to it.
type shapeResult struct {
	Body    []byte
	Mode    string
	Apply   string
	Set     string
	Applied string
	// MaxTokens is the completion ceiling the request now carries, 0 when it
	// states none.
	MaxTokens int
	Dropped   int
}

// sourced is a value and where it came from.
type sourced struct {
	value  string
	source string
}

// pick orders the three places a value can come from. none ignores the preset;
// override puts it ahead of the body.
func pick(apply, header, body, preset string) sourced {
	candidates := []sourced{{header, sourceHeader}, {body, sourceBody}, {preset, sourcePreset}}
	switch apply {
	case applyNone:
		candidates = candidates[:2]
	case applyOverride:
		candidates = []sourced{{header, sourceHeader}, {preset, sourcePreset}, {body, sourceBody}}
	}
	for _, candidate := range candidates {
		if candidate.value != "" {
			return candidate
		}
	}
	return sourced{}
}

// normalizeEffort maps what clients send onto the contract's levels. "none" is
// not an effort: it is the OpenAI spelling of thinking off.
func normalizeEffort(raw string) (effort, thinking string) {
	switch value := strings.ToLower(strings.TrimSpace(raw)); {
	case value == "none":
		return "", "off"
	case value == "minimal":
		return "low", ""
	case effortRank(value) >= 0:
		return value, ""
	}
	return "", ""
}

// shapeRequest applies the contract's precedence to one request. It never
// fails: a body it cannot read is returned untouched, and the capability and
// protocol validation that follows is what refuses a malformed request.
func shapeRequest(in shapeInput) shapeResult {
	result := shapeResult{Body: in.Body, Apply: applyFill, Mode: modeChat}
	payload := map[string]json.RawMessage{}
	if err := json.Unmarshal(in.Body, &payload); err != nil || payload == nil {
		result.Applied = formatApplied(result, nil)
		return result
	}
	shaping := in.Model.Shaping
	caps := in.Model.Capabilities

	// Mode: the sampling header, then X-CIA-Mode, then tools or the Responses
	// route mean agent, else chat.
	switch {
	case validMode(in.Header.Mode):
		result.Mode = in.Header.Mode
	case validMode(in.ModeHint):
		result.Mode = in.ModeHint
	case in.Route == routeResponses || in.HasTools || bodyHasTools(payload):
		result.Mode = modeAgent
	}
	switch {
	case in.Header.ApplyExplicit:
		result.Apply = in.Header.Apply
	case validApplyMode(in.Policy):
		result.Apply = in.Policy
	}
	apply := result.Apply

	var preset ModeShaping
	havePreset := false
	if shaping != nil && apply != applyNone {
		preset, havePreset = shaping.Modes[result.Mode]
	}

	sources := map[string]string{}
	changed := false
	setRaw := func(key string, value any) {
		encoded, err := json.Marshal(value)
		if err != nil {
			return
		}
		payload[key] = encoded
		changed = true
	}

	// Reasoning. The header's thinking and effort, the body's and the preset's
	// are resolved first because the sampling set depends on whether thinking
	// ends up off.
	header := in.Header
	if !caps.Reasoning {
		// A model that is not qualified to reason can only be told not to.
		if header.Thinking == "on" {
			result.Dropped++
			header.Thinking = ""
		}
		if header.Effort != "" {
			result.Dropped++
			header.Effort = ""
		}
	}
	bodyThinking, bodyEffort := readBodyReasoning(in, payload, shaping)
	presetThinking, presetEffort := "", ""
	if havePreset && caps.Reasoning {
		presetThinking, presetEffort = preset.Thinking, preset.Effort.Default
	}
	thinking := pick(apply, header.Thinking, bodyThinking, presetThinking)
	effort := pick(apply, header.Effort, bodyEffort, presetEffort)
	if in.Route == routeAnthropic && !in.Intent.Present {
		// No thinking and no output_config in the body: the client did not ask
		// for reasoning, so nothing may turn it on. Small calls (titles) stay
		// small. An explicit off is harmless and is kept.
		if thinking.value == "on" {
			thinking = sourced{}
		}
		effort = sourced{}
	}
	if thinking.value == "off" {
		effort = sourced{}
	}

	if thinking.value == "off" && (thinking.source == sourceHeader || thinking.source == sourcePreset) {
		// Whatever effort the body also carried is moot, and a model that is
		// not qualified to reason would otherwise refuse it.
		if neutralizeBodyEffort(payload) {
			changed = true
		}
	}
	if shaping != nil {
		kwargs, kwargsOK := readKwargs(payload)
		kwargsChanged := false
		control := shaping.Control
		if thinking.value != "" && control.ThinkingVia == "chat_template_kwargs" && kwargsOK {
			_, native := kwargs[control.ThinkingKey]
			if thinking.source == sourceBody && native {
				sources["thinking"] = sourceBody
			} else {
				encoded, _ := json.Marshal(thinking.value == "on")
				kwargs[control.ThinkingKey] = encoded
				kwargsChanged = true
				sources["thinking"] = thinking.source
			}
		}
		if effort.value != "" && caps.Reasoning && thinking.value != "off" {
			level, expressible := control.nearestLevel(effort.value)
			switch control.EffortVia {
			case "chat_template_kwargs":
				_, native := kwargs[control.EffortKey]
				switch {
				case !kwargsOK:
				case effort.source == sourceBody && native:
					sources["effort"] = sourceBody
				case expressible:
					encoded, _ := json.Marshal(control.Levels[level].Text)
					kwargs[control.EffortKey] = encoded
					kwargsChanged = true
					sources["effort"] = effort.source
				}
			case "reasoning_budget":
				_, nativeA := payload["reasoning_budget_tokens"]
				_, nativeB := payload["thinking_budget_tokens"]
				switch {
				case effort.source == sourceBody && (nativeA || nativeB):
					sources["effort"] = sourceBody
				case expressible:
					setRaw("reasoning_budget_tokens", control.Levels[level].Tokens)
					sources["effort"] = effort.source
				}
			case "top_level":
				// The effort is a top-level request field (Qwen 4: reasoning_effort);
				// llama.cpp answers 500 when it travels only inside
				// chat_template_kwargs. Under the OpenAI spelling the body's value was
				// already read as a level above, so it is rewritten to the nearest one
				// the model expresses; only a differently named key can be native.
				_, native := payload[control.EffortKey]
				switch {
				case control.EffortKey == "":
				case effort.source == sourceBody && native && control.EffortKey != "reasoning_effort":
					sources["effort"] = sourceBody
				case expressible:
					setRaw(control.EffortKey, control.Levels[level].Text)
					sources["effort"] = effort.source
				}
			}
		}
		if kwargsChanged {
			setRaw("chat_template_kwargs", kwargs)
		}
		// Thinking off travels through the thinking key alone. A top-level effort
		// left beside it (the client's own, or the "none" neutralizeBodyEffort
		// wrote) would contradict it, and the template refuses contradicting
		// thinking settings.
		if thinking.value == "off" && control.EffortVia == "top_level" && control.EffortKey != "" {
			if _, present := payload[control.EffortKey]; present {
				delete(payload, control.EffortKey)
				changed = true
			}
		}
	}

	// Sampling set: thinking off selects the card's non-thinking set.
	thinkingState := thinking.value
	if thinkingState == "" {
		switch {
		case !caps.Reasoning:
			thinkingState = "off"
		case havePreset:
			thinkingState = preset.Thinking
		}
	}
	presetValues := map[string]float64{}
	if havePreset {
		setName := preset.Set
		if thinkingState == "off" && preset.SetWhenThinkingOff != "" {
			setName = preset.SetWhenThinkingOff
		}
		if set, ok := shaping.Sets[setName]; ok {
			presetValues = set.values()
			result.Set = setName
		}
	}

	for _, field := range samplingFieldNames {
		bodyValue, inBody := readBodyNumber(payload, field)
		headerValue, inHeader := header.Fields[field]
		presetValue, inPreset := presetValues[field]
		value, source := 0.0, ""
		switch apply {
		case applyNone:
			switch {
			case inHeader:
				value, source = headerValue, sourceHeader
			case inBody:
				value, source = bodyValue, sourceBody
			}
		case applyOverride:
			switch {
			case inHeader:
				value, source = headerValue, sourceHeader
			case inPreset:
				value, source = presetValue, sourcePreset
			case inBody:
				value, source = bodyValue, sourceBody
			}
		default:
			switch {
			case inHeader:
				value, source = headerValue, sourceHeader
			case inBody:
				value, source = bodyValue, sourceBody
			case inPreset:
				value, source = presetValue, sourcePreset
			}
		}
		if source == "" {
			continue
		}
		sources[field] = source
		if source != sourceBody {
			if field == "top_k" {
				setRaw(field, int(value))
			} else {
				setRaw(field, value)
			}
		}
	}

	// Completion ceiling: the smallest of what the header, the body and the
	// preset ask for, never above the model's output ceiling.
	maxKey := "max_tokens"
	switch {
	case in.Route == routeResponses:
		maxKey = "max_output_tokens"
	case in.Route == routeChat:
		if _, hasMax := payload["max_tokens"]; !hasMax {
			if _, hasCompletion := payload["max_completion_tokens"]; hasCompletion {
				maxKey = "max_completion_tokens"
			}
		}
	}
	type ceiling struct {
		value  int
		source string
	}
	var ceilings []ceiling
	if header.MaxTokens > 0 {
		if in.MaxOutput > 0 && header.MaxTokens > in.MaxOutput {
			result.Dropped++
		} else {
			ceilings = append(ceilings, ceiling{header.MaxTokens, sourceHeader})
		}
	}
	bodyMax, bodyHasMax := readBodyInt(payload, maxKey)
	if bodyHasMax && bodyMax >= 1 {
		if in.MaxOutput > 0 && bodyMax > in.MaxOutput {
			bodyMax = in.MaxOutput
		}
		ceilings = append(ceilings, ceiling{bodyMax, sourceBody})
	}
	if havePreset && preset.MaxTokens > 0 {
		value := preset.MaxTokens
		if in.MaxOutput > 0 && value > in.MaxOutput {
			value = in.MaxOutput
		}
		ceilings = append(ceilings, ceiling{value, sourcePreset})
	}
	if len(ceilings) > 0 {
		best := ceilings[0]
		for _, candidate := range ceilings[1:] {
			if candidate.value < best.value {
				best = candidate
			}
		}
		original, _ := readBodyInt(payload, maxKey)
		if !bodyHasMax || best.value != original {
			setRaw(maxKey, best.value)
		}
		result.MaxTokens = best.value
		sources["max_tokens"] = best.source
	}

	if changed {
		if encoded, err := json.Marshal(payload); err == nil {
			result.Body = encoded
		}
	}
	if apply == applyNone {
		result.Set = ""
	}
	result.Applied = formatApplied(result, sources)
	return result
}

// formatApplied renders X-CIA-Sampling-Applied: the names of the fields each
// source supplied, never their values.
func formatApplied(result shapeResult, sources map[string]string) string {
	order := append(append([]string{}, samplingFieldNames...), "thinking", "effort", "max_tokens")
	lists := map[string][]string{}
	for _, name := range order {
		if source, ok := sources[name]; ok {
			lists[source] = append(lists[source], name)
		}
	}
	join := func(names []string) string {
		if len(names) == 0 {
			return "-"
		}
		return strings.Join(names, "+")
	}
	set := result.Set
	if set == "" {
		set = "-"
	}
	return "mode=" + result.Mode + ", set=" + set + ", header=" + join(lists[sourceHeader]) +
		", body=" + join(lists[sourceBody]) + ", preset=" + join(lists[sourcePreset])
}

// ---------------------------------------------------------------- body reading

func bodyHasTools(payload map[string]json.RawMessage) bool {
	for _, key := range []string{"tools", "functions"} {
		if rawHasItems(payload[key]) {
			return true
		}
	}
	return false
}

func readBodyNumber(payload map[string]json.RawMessage, key string) (float64, bool) {
	raw, ok := payload[key]
	if !ok || !rawHasText(raw) {
		return 0, false
	}
	var value float64
	if json.Unmarshal(raw, &value) != nil || math.IsNaN(value) || math.IsInf(value, 0) {
		return 0, false
	}
	return value, true
}

func readBodyInt(payload map[string]json.RawMessage, key string) (int, bool) {
	value, ok := readBodyNumber(payload, key)
	if !ok || value != math.Trunc(value) || value < math.MinInt32 || value > math.MaxInt32 {
		return 0, false
	}
	return int(value), true
}

// readKwargs returns the client's chat_template_kwargs as an editable map. The
// second result is false when the field exists and is not an object, in which
// case it is left exactly as it is.
func readKwargs(payload map[string]json.RawMessage) (map[string]json.RawMessage, bool) {
	kwargs := map[string]json.RawMessage{}
	raw, present := payload["chat_template_kwargs"]
	if !present || !rawHasText(raw) {
		return kwargs, true
	}
	if json.Unmarshal(raw, &kwargs) != nil || kwargs == nil {
		return map[string]json.RawMessage{}, false
	}
	return kwargs, true
}

// readBodyReasoning is what the client itself said about thinking and effort:
// the OpenAI spellings (reasoning_effort, the Responses reasoning object), the
// template's own thinking key, and, for /v1/messages, the original request's
// thinking and output_config.
func readBodyReasoning(in shapeInput, payload map[string]json.RawMessage, shaping *Shaping) (thinking, effort string) {
	if in.Route == routeAnthropic {
		return in.Intent.Thinking, in.Intent.Effort
	}
	read := func(raw json.RawMessage) {
		var text string
		if json.Unmarshal(raw, &text) != nil {
			return
		}
		level, off := normalizeEffort(text)
		if level != "" && effort == "" {
			effort = level
		}
		if off != "" {
			thinking = off
		}
	}
	if raw, ok := payload["reasoning_effort"]; ok {
		read(raw)
	}
	if raw, ok := payload["reasoning"]; ok {
		var reasoning struct {
			Effort json.RawMessage `json:"effort"`
		}
		if json.Unmarshal(raw, &reasoning) == nil && len(reasoning.Effort) > 0 {
			read(reasoning.Effort)
		}
	}
	if shaping != nil {
		kwargs, ok := readKwargs(payload)
		if raw, found := kwargs[shaping.Control.ThinkingKey]; ok && found && shaping.Control.ThinkingKey != "" {
			var enabled bool
			if json.Unmarshal(raw, &enabled) == nil {
				thinking = "on"
				if !enabled {
					thinking = "off"
				}
			}
		}
		// A value the client wrote in the template's own terms is its effort, in
		// the only form that needs no translation.
		_, nativeKey := kwargs[shaping.Control.EffortKey]
		_, nativeBudgetA := payload["reasoning_budget_tokens"]
		_, nativeBudgetB := payload["thinking_budget_tokens"]
		switch shaping.Control.EffortVia {
		case "chat_template_kwargs":
			if ok && nativeKey && shaping.Control.EffortKey != "" {
				effort = effortNative
			}
		case "reasoning_budget":
			if nativeBudgetA || nativeBudgetB {
				effort = effortNative
			}
		case "top_level":
			// Under the OpenAI spelling the field was read as a level above; any
			// other top-level key is the template's own value.
			if key := shaping.Control.EffortKey; key != "" && key != "reasoning_effort" {
				if _, found := payload[key]; found {
					effort = effortNative
				}
			}
		}
	}
	return thinking, effort
}

// neutralizeBodyEffort turns an effort the body carries into the OpenAI
// spelling of "no reasoning", so a request told to stop thinking does not also
// ask for effort. It reports whether anything changed.
func neutralizeBodyEffort(payload map[string]json.RawMessage) bool {
	changed := false
	if raw, ok := payload["reasoning_effort"]; ok {
		var text string
		if json.Unmarshal(raw, &text) == nil && text != "none" {
			payload["reasoning_effort"] = json.RawMessage(`"none"`)
			changed = true
		}
	}
	if raw, ok := payload["reasoning"]; ok {
		var reasoning map[string]json.RawMessage
		if json.Unmarshal(raw, &reasoning) == nil && reasoning != nil {
			var text string
			if effort, has := reasoning["effort"]; has && (json.Unmarshal(effort, &text) != nil || text != "none") {
				reasoning["effort"] = json.RawMessage(`"none"`)
				if encoded, err := json.Marshal(reasoning); err == nil {
					payload["reasoning"] = encoded
					changed = true
				}
			}
		}
	}
	return changed
}

// shape reads the request's shaping headers, shapes the body for model and
// publishes what was applied. The header values are parsed and dropped: they
// are not stored, logged or forwarded, and the response header carries field
// names only.
func (s *Server) shape(w http.ResponseWriter, r *http.Request, route string, body []byte, model Model, hasTools bool, intent anthropicIntent) shapeResult {
	header, dropped := parseSamplingHeader(r.Header.Get(samplingHeaderName))
	result := shapeRequest(shapeInput{
		Route:     route,
		Body:      body,
		Model:     model,
		Header:    header,
		ModeHint:  strings.ToLower(strings.TrimSpace(r.Header.Get(modeHeaderName))),
		Policy:    s.cfg.SamplingPolicy[clientLabel(r, route == routeAnthropic)],
		MaxOutput: model.maxOutputTokens(),
		HasTools:  hasTools,
		Intent:    intent,
	})
	if total := dropped + result.Dropped; total > 0 {
		s.metrics.samplingDropped.Add(uint64(total))
	}
	w.Header().Set(samplingAppliedHeader, result.Applied)
	return result
}

// maxOutputTokens is the model's output ceiling, which every tier shares; zero
// when the manifest states none.
func (m Model) maxOutputTokens() int {
	if m.Profile.MaxOutputTokens != nil {
		return *m.Profile.MaxOutputTokens
	}
	return 0
}
