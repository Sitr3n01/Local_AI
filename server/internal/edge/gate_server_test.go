package edge

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func intPtr(v int) *int { return &v }

func getModels(t *testing.T, server *Server, token string) map[string]any {
	t.Helper()
	request := httptest.NewRequest(http.MethodGet, "http://127.0.0.1:8090/v1/models", nil)
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+token)
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("/v1/models status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	var payload map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &payload); err != nil {
		t.Fatal(err)
	}
	return payload
}

func TestModelListPublishesContextLengthOnBothCatalogsAndOmitsItWhenUnknown(t *testing.T) {
	cfg := testConfig("http://127.0.0.1:19292")
	cfg.Models = []Model{
		{ID: "with-context", Object: "model", OwnedBy: "local", ContextTokens: intPtr(131072), Capabilities: Capabilities{ChatCompletions: true}},
		{ID: "without-context", Object: "model", OwnedBy: "local", Capabilities: Capabilities{ChatCompletions: true}},
	}
	cfg.PublicModelID = "with-context"
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}

	byID := func(payload map[string]any) map[string]map[string]any {
		result := map[string]map[string]any{}
		for _, raw := range payload["data"].([]any) {
			entry := raw.(map[string]any)
			result[entry["cia_real_model_id"].(string)] = entry
		}
		return result
	}

	openai := getModels(t, server, testInferenceToken)
	entries := map[string]map[string]any{}
	for _, raw := range openai["data"].([]any) {
		entry := raw.(map[string]any)
		entries[entry["id"].(string)] = entry
	}
	if got := entries["with-context"]["context_length"]; got != float64(131072) {
		t.Fatalf("OpenAI catalog context_length = %v, want 131072", got)
	}
	if _, present := entries["without-context"]["context_length"]; present {
		t.Fatalf("an unknown context was published: %v", entries["without-context"])
	}
	// The fields that were already part of the contract are unchanged.
	for _, field := range []string{"id", "object", "owned_by"} {
		if _, present := entries["with-context"][field]; !present {
			t.Errorf("existing field %q disappeared", field)
		}
	}
	for _, internal := range []string{"artifact_path", "runtime", "profile", "checkpoints", "peak_commit_gib"} {
		if _, present := entries["with-context"][internal]; present {
			t.Errorf("operator-only field %q reached /v1/models", internal)
		}
	}

	claude := byID(getModels(t, server, testClaudeGatewayToken))
	if claude["with-context"]["context_length"] != float64(131072) || claude["with-context"]["max_input_tokens"] != float64(131072) {
		t.Fatalf("Claude catalog = %v, want context_length and the existing max_input_tokens", claude["with-context"])
	}
	if _, present := claude["without-context"]["context_length"]; present {
		t.Fatalf("Claude catalog published an unknown context: %v", claude["without-context"])
	}
	if claude["with-context"]["anthropic_family_tier"] != claudeDesktopCompatibilityTier {
		t.Fatalf("Claude catalog lost its tier: %v", claude["with-context"])
	}
}

// holdGate occupies the single slot and returns its release.
func holdGate(t *testing.T, server *Server, client string) func() {
	t.Helper()
	release, err := server.gate.acquireFor(context.Background(), gateRequest{Client: client, Model: "local-coding"})
	if err != nil {
		t.Fatal(err)
	}
	return release
}

func TestNonInferenceEndpointsNeverWaitForTheGate(t *testing.T) {
	server, _ := newTestServer(t, maintenanceBackend(nil))
	server.memoryStatus = fixedMemory(32, 24)
	// No queue at all and a long wait: anything that touched the gate would
	// either be refused or hang for the full wait.
	server.gate = newGate(1, 0, time.Minute)
	release := holdGate(t, server, clientEigent)
	defer release()

	start := time.Now()
	for _, token := range []string{testInferenceToken, testClaudeGatewayToken} {
		getModels(t, server, token)
	}
	for _, path := range []string{"/livez", "/api/v1/status", inferenceTelemetryPath} {
		if recorder := controlRequest(t, server.ControlHandler(), http.MethodGet, path, nil); recorder.Code != http.StatusOK {
			t.Errorf("%s with the gate busy = %d: %s", path, recorder.Code, recorder.Body.String())
		}
	}
	// Readiness is about the upstream and capacity, not the queue: a busy gate
	// must not make it answer 429.
	if recorder := controlRequest(t, server.ControlHandler(), http.MethodGet, "/readyz", nil); recorder.Code == http.StatusTooManyRequests {
		t.Errorf("/readyz answered 429 with the gate busy")
	}
	if recorder := controlRequest(t, server.ControlHandler(), http.MethodGet, "/metrics", nil); recorder.Code != http.StatusOK {
		t.Errorf("/metrics with the gate busy = %d", recorder.Code)
	}
	if elapsed := time.Since(start); elapsed > 5*time.Second {
		t.Fatalf("non-inference endpoints took %v with the gate busy", elapsed)
	}
	if snapshot := server.gate.snapshot(); snapshot.Rejected != 0 || snapshot.Queued != 0 {
		t.Fatalf("a non-inference request touched the gate: %+v", snapshot)
	}
}

func TestStatusReportsWhoHoldsTheSlotAndHowLongOthersHaveWaited(t *testing.T) {
	server, _ := newTestServer(t, maintenanceBackend(nil))
	server.memoryStatus = fixedMemory(32, 24)
	server.gate = newGate(1, 4, time.Minute)
	release := holdGate(t, server, clientEigent)
	defer release()
	go func() {
		_, _ = server.gate.acquireFor(context.Background(), gateRequest{Client: clientClaudeLocal, Model: "local-coding"})
	}()
	waitForQueued(t, server.gate, 1)
	time.Sleep(15 * time.Millisecond)

	for _, path := range []string{"/api/v1/status", inferenceTelemetryPath} {
		recorder := controlRequest(t, server.ControlHandler(), http.MethodGet, path, nil)
		var payload struct {
			Gate gateSnapshot `json:"gate"`
		}
		if err := json.Unmarshal(recorder.Body.Bytes(), &payload); err != nil {
			t.Fatalf("%s: %v", path, err)
		}
		gate := payload.Gate
		if gate.Active != 1 || gate.Queued != 1 || gate.ActiveClient != clientEigent || gate.ActiveModel != "local-coding" {
			t.Errorf("%s gate = %+v", path, gate)
		}
		if gate.OldestWaitMS < 10 {
			t.Errorf("%s oldest_wait_ms = %d, want the time the queued request has waited", path, gate.OldestWaitMS)
		}
		if gate.MaxActive != 1 || gate.MaxQueue != 4 || gate.WaitSeconds != 60 {
			t.Errorf("%s existing gate fields changed: %+v", path, gate)
		}
		body := recorder.Body.String()
		for _, secret := range []string{testInferenceToken, testAdminToken, testRouterToken, testClaudeGatewayToken} {
			if strings.Contains(body, secret) {
				t.Errorf("%s leaked a credential", path)
			}
		}
		if path == "/api/v1/status" {
			for _, key := range []string{`"active_client":"eigent"`, `"active_model":"local-coding"`, `"oldest_wait_ms"`, `"queued":1`} {
				if !strings.Contains(strings.ReplaceAll(body, " ", ""), key) {
					t.Errorf("status lacks %s", key)
				}
			}
		}
	}
}

func chatBody() []byte {
	return []byte(`{"model":"local-coding","messages":[{"role":"user","content":"hi"}]}`)
}

func TestQueueRefusalsAdvertiseARealisticRetryAfter(t *testing.T) {
	server, _ := newTestServer(t, maintenanceBackend(nil))
	server.memoryStatus = fixedMemory(32, 24)
	clock := newFakeClock()
	server.gate = gateWithServiceTimes(t, clock, 0, 40*time.Second)
	release := holdGate(t, server, clientEigent)
	defer release()

	// Queue of zero: the request is refused outright. One position times the
	// 40 s mean the gate has seen.
	refused := dataRequest(t, server.DataHandler(), http.MethodPost, "/v1/chat/completions", chatBody())
	if refused.Code != http.StatusTooManyRequests || errorCode(t, refused) != "queue_full" {
		t.Fatalf("OpenAI refusal = %d %s", refused.Code, refused.Body.String())
	}
	if got := refused.Header().Get("Retry-After"); got != "40" {
		t.Fatalf("OpenAI Retry-After = %q, want 40 (not the old constant 1)", got)
	}

	messages := []byte(`{"model":"` + claudeExternalModelID("local-coding") + `","max_tokens":16,"messages":[{"role":"user","content":"hello"}]}`)
	claude := anthropicRequest(t, server.DataHandler(), http.MethodPost, "/v1/messages", messages)
	if claude.Code != http.StatusTooManyRequests || anthropicErrorType(t, claude.Body.String()) != "overloaded_error" {
		t.Fatalf("Anthropic refusal = %d %s", claude.Code, claude.Body.String())
	}
	if got := claude.Header().Get("Retry-After"); got != "40" {
		t.Fatalf("Anthropic Retry-After = %q, want 40", got)
	}
}

func TestTimeoutRefusalCarriesRetryAfterFromItsQueuePosition(t *testing.T) {
	server, _ := newTestServer(t, maintenanceBackend(nil))
	server.memoryStatus = fixedMemory(32, 24)
	clock := newFakeClock()
	server.gate = gateWithServiceTimes(t, clock, 4, 25*time.Second)
	server.gate.waits = clientWaits{interactive: 50 * time.Millisecond, agent: time.Minute}
	release := holdGate(t, server, clientEigent)
	defer release()

	refused := dataRequest(t, server.DataHandler(), http.MethodPost, "/v1/chat/completions", chatBody())
	if refused.Code != http.StatusTooManyRequests || errorCode(t, refused) != "queue_timeout" {
		t.Fatalf("refusal = %d %s", refused.Code, refused.Body.String())
	}
	if got := refused.Header().Get("Retry-After"); got != "25" {
		t.Fatalf("Retry-After = %q, want 25 (first in line x 25 s mean)", got)
	}
}

func TestQueuedAgentOutlastsTheInteractiveLimitThroughTheHTTPPath(t *testing.T) {
	server, _ := newTestServer(t, maintenanceBackend(nil))
	server.memoryStatus = fixedMemory(32, 24)
	server.gate = newGate(1, 4, 60*time.Millisecond)
	server.gate.waits = clientWaits{interactive: 60 * time.Millisecond, agent: 5 * time.Second}
	release := holdGate(t, server, clientClaudeLocal)

	agent := make(chan int, 1)
	go func() {
		request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions", bytes.NewReader(chatBody()))
		request.Host = "127.0.0.1:8090"
		request.Header.Set("Authorization", "Bearer "+testInferenceToken)
		request.Header.Set("Content-Type", "application/json")
		request.Header.Set("User-Agent", "OpenAI/Python 1.99.0")
		recorder := httptest.NewRecorder()
		server.DataHandler().ServeHTTP(recorder, request)
		agent <- recorder.Code
	}()
	waitForQueued(t, server.gate, 1)

	interactive := dataRequest(t, server.DataHandler(), http.MethodPost, "/v1/chat/completions", chatBody())
	if interactive.Code != http.StatusTooManyRequests || errorCode(t, interactive) != "queue_timeout" {
		t.Fatalf("interactive request = %d %s", interactive.Code, interactive.Body.String())
	}
	select {
	case code := <-agent:
		t.Fatalf("the agent request was answered %d before the slot was released", code)
	default:
	}
	release()
	select {
	case code := <-agent:
		if code != http.StatusOK {
			t.Fatalf("agent request finished with %d", code)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("agent request was never served")
	}
}

func probeBody(model string) []byte {
	return []byte(`{"model":"` + model + `","max_tokens":1,"messages":[{"role":"user","content":"."}]}`)
}

func TestHealthProbeIsAnsweredWithoutInferenceOnlyWhileTheGateIsBusy(t *testing.T) {
	var upstreamCalls atomic.Int64
	server, _ := newTestServer(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/v1/chat/completions":
			upstreamCalls.Add(1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"id":"c1","choices":[{"message":{"content":"ok"},"finish_reason":"length"}],"usage":{"prompt_tokens":3,"completion_tokens":1}}`)
		case "/running":
			_, _ = io.WriteString(w, `{"running":[]}`)
		default:
			_, _ = io.WriteString(w, `{}`)
		}
	}))
	server.memoryStatus = fixedMemory(32, 24)
	model := claudeExternalModelID("local-coding")

	// Idle: the probe is real inference, so an idle server still proves it can
	// load and generate.
	idle := anthropicRequest(t, server.DataHandler(), http.MethodPost, "/v1/messages?beta=true", probeBody(model))
	if idle.Code != http.StatusOK || upstreamCalls.Load() != 1 {
		t.Fatalf("idle probe = %d, upstream calls %d, want a real inference: %s", idle.Code, upstreamCalls.Load(), idle.Body.String())
	}

	release := holdGate(t, server, clientEigent)
	busy := anthropicRequest(t, server.DataHandler(), http.MethodPost, "/v1/messages?beta=true", probeBody(model))
	if busy.Code != http.StatusOK || upstreamCalls.Load() != 1 {
		t.Fatalf("busy probe = %d, upstream calls %d, want an answer without inference: %s", busy.Code, upstreamCalls.Load(), busy.Body.String())
	}
	var message struct {
		Type       string `json:"type"`
		Role       string `json:"role"`
		Model      string `json:"model"`
		StopReason string `json:"stop_reason"`
		Content    []struct {
			Type string `json:"type"`
			Text string `json:"text"`
		} `json:"content"`
	}
	if err := json.Unmarshal(busy.Body.Bytes(), &message); err != nil {
		t.Fatal(err)
	}
	if message.Type != "message" || message.Role != "assistant" || message.Model != model || len(message.Content) != 1 || message.Content[0].Text != "" {
		t.Fatalf("synthetic reply is not a well-formed empty message: %s", busy.Body.String())
	}
	if server.metrics.healthProbes.Load() != 1 {
		t.Fatalf("shortcut counter = %d, want 1", server.metrics.healthProbes.Load())
	}
	if snapshot := server.gate.snapshot(); snapshot.Queued != 0 || snapshot.Rejected != 0 {
		t.Fatalf("the probe touched the queue: %+v", snapshot)
	}

	// Anything that is not exactly the probe still queues behind the slot.
	for name, body := range map[string]string{
		"two tokens":  `{"model":"` + model + `","max_tokens":2,"messages":[{"role":"user","content":"."}]}`,
		"real prompt": `{"model":"` + model + `","max_tokens":1,"messages":[{"role":"user","content":"hello"}]}`,
		"streamed":    `{"model":"` + model + `","max_tokens":1,"stream":true,"messages":[{"role":"user","content":"."}]}`,
		"with system": `{"model":"` + model + `","max_tokens":1,"system":"s","messages":[{"role":"user","content":"."}]}`,
	} {
		server.gate = newGate(1, 0, time.Minute)
		held := holdGate(t, server, clientEigent)
		response := anthropicRequest(t, server.DataHandler(), http.MethodPost, "/v1/messages", []byte(body))
		held()
		if response.Code != http.StatusTooManyRequests {
			t.Errorf("%s: status = %d, want it to meet the gate (429)", name, response.Code)
		}
	}
	release()

	// The shortcut can be turned off.
	server.cfg.HealthProbeShortcut = false
	server.gate = newGate(1, 0, time.Minute)
	held := holdGate(t, server, clientEigent)
	defer held()
	if response := anthropicRequest(t, server.DataHandler(), http.MethodPost, "/v1/messages", probeBody(model)); response.Code != http.StatusTooManyRequests {
		t.Fatalf("with the shortcut off a busy probe = %d, want 429", response.Code)
	}
}

func TestHealthProbeRecognition(t *testing.T) {
	for body, want := range map[string]bool{
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"."}]}`:                                                         true,
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":[{"type":"text","text":"."}]}]}`:                                true,
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":" . "}]}`:                                                       true,
		`{"model":"m","max_tokens":1,"messages":[{"role":"assistant","content":"."}]}`:                                                    false,
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"."},{"role":"user","content":"."}]}`:                           false,
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"."}],"tools":[{"name":"t","input_schema":{"type":"object"}}]}`: false,
		`{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"hi"}]}`:                                                        false,
	} {
		converted, err := decodeAnthropicRequest([]byte(body))
		if err != nil {
			t.Fatalf("%s: %v", body, err)
		}
		if converted.healthProbe != want {
			t.Errorf("healthProbe = %v, want %v for %s", converted.healthProbe, want, body)
		}
	}
}

func TestRetryAfterHeaderIsAWholeNumberOfSeconds(t *testing.T) {
	recorder := httptest.NewRecorder()
	setRetryAfter(recorder, &gateError{err: errQueueFull, retryAfter: 90 * time.Second})
	if got := recorder.Header().Get("Retry-After"); got != "90" {
		t.Fatalf("Retry-After = %q", got)
	}
	recorder = httptest.NewRecorder()
	setRetryAfter(recorder, errQueueFull)
	if got, _ := strconv.Atoi(recorder.Header().Get("Retry-After")); got != 1 {
		t.Fatalf("a refusal with no estimate advertised %q, want the old 1", recorder.Header().Get("Retry-After"))
	}
}
