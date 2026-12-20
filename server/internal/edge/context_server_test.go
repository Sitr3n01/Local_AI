package edge

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// fakeRouter is a llama-swap stand-in that knows router keys. It records what
// the edge asked of it, in order, so a test can say what was unloaded, loaded
// and served, and when. Its tokenizer is a fixed number of body bytes per
// token, which is how a test makes the edge's estimate right or wrong.
type fakeRouter struct {
	t *testing.T

	mu      sync.Mutex
	running string
	events  []string
	windows map[string]int

	bytesPerToken float64
	// healthEntered is signalled when a health (load) request arrives, and the
	// load then waits for healthRelease; both nil means loads are instant.
	healthEntered chan string
	healthRelease chan struct{}
	// chatHook runs when a completion request arrives, before it is answered.
	chatHook func(key string, call int)
	// forceOverflow makes the first N completions overflow whatever their size,
	// reporting forcedPrompt tokens, which is how a test makes a retry overflow
	// again.
	forceOverflow int
	forcedPrompt  int

	chatCalls  atomic.Int64
	lastBodies [][]byte
	lastModels []string
}

func newFakeRouter(t *testing.T, models ...Model) *fakeRouter {
	router := &fakeRouter{t: t, windows: map[string]int{}, bytesPerToken: 4}
	for _, model := range models {
		for _, tier := range model.tierList() {
			router.windows[tier.Key] = tier.Tokens
			for _, variant := range tier.Variants {
				router.windows[variant.Key] = variant.Tokens
			}
		}
	}
	return router
}

func (f *fakeRouter) record(event string) {
	f.mu.Lock()
	f.events = append(f.events, event)
	f.mu.Unlock()
}

func (f *fakeRouter) log() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.events...)
}

func (f *fakeRouter) setRunning(key string) {
	f.mu.Lock()
	f.running = key
	f.mu.Unlock()
}

func (f *fakeRouter) runningKey() string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.running
}

func (f *fakeRouter) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	switch {
	case r.URL.Path == "/running":
		w.Header().Set("Content-Type", "application/json")
		if key := f.runningKey(); key != "" {
			_, _ = fmt.Fprintf(w, `{"running":[{"model":%q,"state":"ready"}]}`, key)
		} else {
			_, _ = io.WriteString(w, `{"running":[]}`)
		}
	case r.URL.Path == "/api/models/unload":
		f.record("unload")
		f.setRunning("")
		_, _ = io.WriteString(w, `{"status":"ok"}`)
	case strings.HasPrefix(r.URL.Path, "/api/models/unload/"):
		f.record("unload:" + strings.TrimPrefix(r.URL.Path, "/api/models/unload/"))
		f.setRunning("")
		_, _ = io.WriteString(w, `{"status":"ok"}`)
	case strings.HasPrefix(r.URL.Path, "/upstream/") && strings.HasSuffix(r.URL.Path, "/health"):
		key := strings.TrimSuffix(strings.TrimPrefix(r.URL.Path, "/upstream/"), "/health")
		f.record("load:" + key)
		if f.healthEntered != nil {
			f.healthEntered <- key
			<-f.healthRelease
		}
		f.setRunning(key)
		_, _ = io.WriteString(w, `{"status":"ok"}`)
	case r.URL.Path == "/v1/chat/completions" || r.URL.Path == "/v1/responses":
		f.chat(w, r)
	default:
		f.t.Errorf("unexpected router route %s", r.URL.Path)
		http.NotFound(w, r)
	}
}

func (f *fakeRouter) chat(w http.ResponseWriter, r *http.Request) {
	body, _ := io.ReadAll(r.Body)
	var request struct {
		Model  string `json:"model"`
		Stream bool   `json:"stream"`
	}
	_ = json.Unmarshal(body, &request)
	call := int(f.chatCalls.Add(1))
	f.mu.Lock()
	f.lastBodies = append(f.lastBodies, body)
	f.lastModels = append(f.lastModels, request.Model)
	f.mu.Unlock()
	f.record("chat:" + request.Model)
	if f.chatHook != nil {
		f.chatHook(request.Model, call)
	}
	if f.runningKey() != request.Model {
		// A model without tiers loads on its first request, as llama-swap does.
		f.record("load:" + request.Model)
		f.setRunning(request.Model)
	}
	tokens := int(float64(len(body)) / f.bytesPerToken)
	window := f.windows[request.Model]
	forced := call <= f.forceOverflow
	if forced {
		tokens = f.forcedPrompt
	}
	if forced || (window > 0 && tokens > window) {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusBadRequest)
		_, _ = fmt.Fprintf(w, `{"error":{"code":400,"message":"request (%d tokens) exceeds the available context size (%d tokens), try increasing it","type":"exceed_context_size_error","n_prompt_tokens":%d,"n_ctx":%d}}`, tokens, window, tokens, window)
		return
	}
	if request.Stream {
		w.Header().Set("Content-Type", "text/event-stream")
		_, _ = fmt.Fprintf(w, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\n")
		_, _ = fmt.Fprintf(w, "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":%d,\"completion_tokens\":1}}\n\n", tokens)
		_, _ = io.WriteString(w, "data: [DONE]\n\n")
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_, _ = fmt.Fprintf(w, `{"id":"x","choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":%d,"completion_tokens":1}}`, tokens)
}

func (f *fakeRouter) chatBodies() [][]byte {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([][]byte(nil), f.lastBodies...)
}

// newTierServer wires the edge to a fake router and the given models. The
// first model is the public one. Memory is plentiful unless a test changes it.
func newTierServer(t *testing.T, router http.Handler, mutate func(*Config), models ...Model) (*Server, *httptest.Server) {
	t.Helper()
	backend := httptest.NewServer(router)
	t.Cleanup(backend.Close)
	cfg := testConfig(backend.URL)
	cfg.Models, cfg.PublicModelID = models, models[0].ID
	cfg.QueueWait = 5 * time.Second
	if mutate != nil {
		mutate(&cfg)
	}
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	server.memoryStatus = fixedMemory(64, 64)
	return server, backend
}

// promptBody is a chat request of roughly the given size in bytes.
func promptBody(model string, bytes int, extra string) string {
	filler := strings.Repeat("x", bytes)
	return fmt.Sprintf(`{"model":%q,"max_tokens":100,%s"messages":[{"role":"user","content":%q}]}`, model, extra, filler)
}

func post(t *testing.T, server *Server, path, body string, headers map[string]string) *httptest.ResponseRecorder {
	t.Helper()
	request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090"+path, strings.NewReader(body))
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+testInferenceToken)
	request.Header.Set("Content-Type", "application/json")
	for name, value := range headers {
		request.Header.Set(name, value)
	}
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	return recorder
}

func postMessages(t *testing.T, server *Server, body string, headers map[string]string) *httptest.ResponseRecorder {
	t.Helper()
	request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/messages", strings.NewReader(body))
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+testClaudeGatewayToken)
	request.Header.Set("Content-Type", "application/json")
	for name, value := range headers {
		request.Header.Set(name, value)
	}
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	return recorder
}

func contextHeaders(recorder *httptest.ResponseRecorder) string {
	return recorder.Header().Get(contextTierHeader) + "/" + recorder.Header().Get(contextWindowHeader) + "/" + recorder.Header().Get(contextEventHeader)
}

func TestTieredRequestsLoadTheSmallestTierThenStaySticky(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)

	first := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), nil)
	if first.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", first.Code, first.Body.String())
	}
	if got := contextHeaders(first); got != "32k/32768/cold" {
		t.Fatalf("headers = %s, want 32k/32768/cold", got)
	}
	if got := fmt.Sprint(router.log()); got != "[load:tiered--32k chat:tiered--32k]" {
		t.Fatalf("router saw %s", got)
	}

	second := post(t, server, "/v1/chat/completions", promptBody("tiered", 8000, ""), nil)
	if got := contextHeaders(second); got != "32k/32768/none" {
		t.Fatalf("second request headers = %s", got)
	}
	if got := len(router.log()); got != 3 {
		t.Fatalf("a sticky request touched the router: %v", router.log())
	}
	// The body reached the router with its model rewritten to the tier's key and
	// every other field as the client sent it.
	var forwarded map[string]any
	_ = json.Unmarshal(router.chatBodies()[0], &forwarded)
	if forwarded["model"] != "tiered--32k" || forwarded["max_tokens"] != float64(100) || forwarded["messages"] == nil {
		t.Fatalf("forwarded body = %v", forwarded)
	}
}

func TestGrowthUnloadsThenLoadsTheLargerTierInOrder(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	router.setRunning("tiered--32k")

	grown := post(t, server, "/v1/chat/completions", promptBody("tiered", 150000, ""), nil)
	if grown.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", grown.Code, grown.Body.String())
	}
	if got := contextHeaders(grown); got != "64k/65536/grow" {
		t.Fatalf("headers = %s, want 64k/65536/grow", got)
	}
	if got := fmt.Sprint(router.log()); got != "[unload load:tiered--64k chat:tiered--64k]" {
		t.Fatalf("router saw %s, want unload, load, chat in that order", got)
	}
	var status map[string]any
	_ = json.Unmarshal(controlRequest(t, server.ControlHandler(), http.MethodGet, "/api/v1/status", nil).Body.Bytes(), &status)
	loaded := map[string]any{}
	for _, raw := range status["models"].([]any) {
		entry := raw.(map[string]any)
		loaded[entry["id"].(string)] = entry["loaded_tier"]
	}
	if loaded["tiered"] != "64k" {
		t.Fatalf("status loaded_tier = %v, want 64k", loaded["tiered"])
	}
	gate := status["gate"].(map[string]any)
	if value, present := gate["reloading"]; !present || value != nil {
		t.Fatalf("gate.reloading = %v (present=%v), want null once the reload ended", value, present)
	}
}

func TestStatusReportsNullWhenNothingIsLoaded(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	server, _ := newTierServer(t, newFakeRouter(t, model), nil, model)
	var status struct {
		Models []struct {
			ID         string  `json:"id"`
			LoadedTier *string `json:"loaded_tier"`
		} `json:"models"`
	}
	body := controlRequest(t, server.ControlHandler(), http.MethodGet, "/api/v1/status", nil).Body.Bytes()
	if err := json.Unmarshal(body, &status); err != nil || len(status.Models) != 1 || status.Models[0].LoadedTier != nil {
		t.Fatalf("status models = %+v, %v", status.Models, err)
	}
	if !strings.Contains(string(body), `"loaded_tier":null`) || !strings.Contains(string(body), `"reloading":null`) {
		t.Fatalf("loaded_tier and reloading must be present and null: %s", body)
	}
}

func TestAnotherModelLoadedIsASwitchWithTheColdMargin(t *testing.T) {
	tiered := tieredTestModel("tiered", k32, k64, k128)
	other := tieredTestModel("other", k32, k64)
	router := newFakeRouter(t, tiered, other)
	server, _ := newTierServer(t, router, nil, tiered, other)
	router.setRunning("other--64k")
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), nil)
	if got := contextHeaders(response); got != "32k/32768/switch" {
		t.Fatalf("headers = %s", got)
	}
	if got := fmt.Sprint(router.log()); got != "[unload load:tiered--32k chat:tiered--32k]" {
		t.Fatalf("router saw %s", got)
	}
}

func TestManualContextIsAtLeastTheNamedTier(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128, k1024)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)

	named := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{contextHeader: "64k"})
	if got := contextHeaders(named); got != "64k/65536/cold" {
		t.Fatalf("headers = %s", got)
	}
	// A smaller tier asked for while a larger one is loaded uses the loaded one:
	// two clients must not reload the model against each other.
	smaller := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{contextHeader: "32k"})
	if got := contextHeaders(smaller); got != "64k/65536/none" {
		t.Fatalf("headers = %s", got)
	}
	larger := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{contextHeader: "128k"})
	if got := contextHeaders(larger); got != "128k/131072/grow" {
		t.Fatalf("headers = %s", got)
	}
	// Auto afterwards does not shrink it either.
	auto := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), nil)
	if got := contextHeaders(auto); got != "128k/131072/none" {
		t.Fatalf("headers = %s", got)
	}
}

func TestExperimentalTierIsServedOnlyByName(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k1024)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)

	// 1.2 MB of prompt: more than the 64k ceiling holds, less than 1024k.
	huge := post(t, server, "/v1/chat/completions", promptBody("tiered", 400000, ""), nil)
	if huge.Code != http.StatusBadRequest || errorCode(t, huge) != "context_length_exceeded" {
		t.Fatalf("auto must refuse what only the experimental tier holds: %d %s", huge.Code, huge.Body.String())
	}
	if len(router.log()) != 0 {
		t.Fatalf("a refused prompt touched the router: %v", router.log())
	}
	named := post(t, server, "/v1/chat/completions", promptBody("tiered", 400000, ""), map[string]string{contextHeader: "1024k"})
	if named.Code != http.StatusOK || contextHeaders(named) != "1024k/1048576/cold" {
		t.Fatalf("by name: %d %s %s", named.Code, contextHeaders(named), named.Body.String())
	}
	// Once loaded, an automatic request keeps it rather than shrinking.
	again := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), nil)
	if got := contextHeaders(again); got != "1024k/1048576/none" {
		t.Fatalf("headers = %s", got)
	}
}

func TestKillSwitchAlwaysLoadsTheCeiling(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, func(cfg *Config) { cfg.ContextAuto = false }, model)
	first := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{contextHeader: "32k"})
	if got := contextHeaders(first); got != "128k/131072/cold" {
		t.Fatalf("headers = %s", got)
	}
	if got := fmt.Sprint(router.log()); got != "[load:tiered--128k chat:tiered--128k]" {
		t.Fatalf("router saw %s", got)
	}
}

func TestContextAutoSwitchFromEnvironment(t *testing.T) {
	for _, test := range []struct {
		value string
		want  bool
		bad   bool
	}{{"", true, false}, {"off", false, false}, {"OFF", false, false}, {"on", true, false}, {"false", false, false}, {"0", false, false}, {"1", true, false}, {"maybe", false, true}} {
		t.Setenv("CIA_EDGE_CONTEXT_AUTO", test.value)
		got, err := envSwitch("CIA_EDGE_CONTEXT_AUTO", true)
		if (err != nil) != test.bad || (!test.bad && got != test.want) {
			t.Errorf("CIA_EDGE_CONTEXT_AUTO=%q gave %v, %v", test.value, got, err)
		}
	}
}

func TestUnknownContextHeaderIsServedAsAutoAndCounted(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	server, _ := newTierServer(t, newFakeRouter(t, model), nil, model)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{contextHeader: "3000k"})
	if response.Code != http.StatusOK || contextHeaders(response) != "32k/32768/cold" {
		t.Fatalf("%d %s", response.Code, contextHeaders(response))
	}
	var status struct {
		Context struct {
			Unknown uint64 `json:"unknown_tier_requests"`
			Auto    bool   `json:"auto"`
		} `json:"context"`
	}
	_ = json.Unmarshal(controlRequest(t, server.ControlHandler(), http.MethodGet, "/api/v1/status", nil).Body.Bytes(), &status)
	if status.Context.Unknown != 1 || !status.Context.Auto {
		t.Fatalf("status context = %+v", status.Context)
	}
}

// What a model without tiers receives and returns is what it always was.
func TestModelWithoutTiersIsServedExactlyAsBefore(t *testing.T) {
	window := 65536
	maxOutput := 8192
	model := Model{ID: "plain", Object: "model", OwnedBy: "local", State: "candidate", Deployments: []string{"canary"},
		Capabilities: Capabilities{ChatCompletions: true, Streaming: true}, ContextTokens: &window}
	model.Profile.MaxOutputTokens = &maxOutput
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	body := promptBody("plain", 2000, `"temperature":0.3,`)
	response := post(t, server, "/v1/chat/completions", body, map[string]string{contextHeader: "32k"})
	if response.Code != http.StatusOK {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	// No tier health call, the body untouched byte for byte, the model's own
	// ID as the router key.
	if got := fmt.Sprint(router.log()); got != "[chat:plain load:plain]" {
		t.Fatalf("router saw %s", got)
	}
	if !bytes.Equal(router.chatBodies()[0], []byte(body)) {
		t.Fatalf("the body was rewritten:\n got %s\nwant %s", router.chatBodies()[0], body)
	}
	if got := contextHeaders(response); got != "64k/65536/cold" {
		t.Fatalf("headers = %s", got)
	}
	// It is also not refused for being long before it reaches the runtime: the
	// runtime decides, and its refusal is translated.
	router.bytesPerToken = 0.5
	long := post(t, server, "/v1/chat/completions", promptBody("plain", 40000, ""), nil)
	if long.Code != http.StatusBadRequest || errorCode(t, long) != "context_length_exceeded" || !strings.Contains(long.Body.String(), `"tier":"64k"`) {
		t.Fatalf("%d %s", long.Code, long.Body.String())
	}
	var detail struct {
		Error struct {
			Prompt int `json:"n_prompt_tokens"`
			Ctx    int `json:"n_ctx"`
		} `json:"error"`
	}
	_ = json.Unmarshal(long.Body.Bytes(), &detail)
	if detail.Error.Ctx != 65536 || detail.Error.Prompt < 65536 {
		t.Fatalf("overflow sizes = %+v", detail.Error)
	}
	if router.chatCalls.Load() != 2 {
		t.Fatalf("a model without tiers must not be retried: %d chat calls", router.chatCalls.Load())
	}
}

func TestRuntimeRejectionsThatAreNotOverflowsPassThroughUnchanged(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	const rejection = `{"error":{"code":400,"message":"bad grammar","type":"invalid_request_error"}}`
	server, _ := newTierServer(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/running":
			_, _ = io.WriteString(w, `{"running":[{"model":"tiered--32k","state":"ready"}]}`)
		default:
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusBadRequest)
			_, _ = io.WriteString(w, rejection)
		}
	}), nil, model)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 100, ""), nil)
	if response.Code != http.StatusBadRequest || strings.TrimSpace(response.Body.String()) != rejection {
		t.Fatalf("%d %q", response.Code, response.Body.String())
	}
}

// ---------------------------------------------------------------- overflow retry

// A tokenizer that counts more tokens than the edge estimated makes the first
// tier too small, which the runtime reports as a 400 before any output.
func overflowingRouter(t *testing.T, model Model) *fakeRouter {
	router := newFakeRouter(t, model)
	router.bytesPerToken = 1.5
	return router
}

type probeWriter struct {
	*httptest.ResponseRecorder
	mu    sync.Mutex
	wrote bool
}

func (p *probeWriter) WriteHeader(code int) {
	p.mu.Lock()
	p.wrote = true
	p.mu.Unlock()
	p.ResponseRecorder.WriteHeader(code)
}

func (p *probeWriter) Write(data []byte) (int, error) {
	p.mu.Lock()
	p.wrote = true
	p.mu.Unlock()
	return p.ResponseRecorder.Write(data)
}

func (p *probeWriter) anythingWritten() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.wrote
}

func TestOverflowRetriesOnceOnALargerTierBeforeWritingAnything(t *testing.T) {
	for _, stream := range []bool{false, true} {
		t.Run(fmt.Sprintf("stream=%v", stream), func(t *testing.T) {
			model := tieredTestModel("tiered", k32, k64, k128)
			router := overflowingRouter(t, model)
			server, _ := newTierServer(t, router, nil, model)
			writer := &probeWriter{ResponseRecorder: httptest.NewRecorder()}
			var writtenBeforeRetry atomic.Bool
			router.chatHook = func(key string, call int) {
				if call == 2 {
					writtenBeforeRetry.Store(writer.anythingWritten())
				}
			}
			extra := ""
			if stream {
				extra = `"stream":true,`
			}
			request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions", strings.NewReader(promptBody("tiered", 60000, extra)))
			request.Host = "127.0.0.1:8090"
			request.Header.Set("Authorization", "Bearer "+testInferenceToken)
			request.Header.Set("Content-Type", "application/json")
			server.DataHandler().ServeHTTP(writer, request)

			if writer.Code != http.StatusOK {
				t.Fatalf("status = %d: %s", writer.Code, writer.Body.String())
			}
			if writtenBeforeRetry.Load() {
				t.Fatal("the client was written to before the retry")
			}
			if got := contextHeaders(writer.ResponseRecorder); got != "64k/65536/retry-grow" {
				t.Fatalf("headers = %s", got)
			}
			want := "[load:tiered--32k chat:tiered--32k unload load:tiered--64k chat:tiered--64k]"
			if got := fmt.Sprint(router.log()); got != want {
				t.Fatalf("router saw %s\nwant %s", got, want)
			}
			if router.chatCalls.Load() != 2 {
				t.Fatalf("chat calls = %d, want exactly one retry", router.chatCalls.Load())
			}
			if stream && (!strings.HasPrefix(writer.Body.String(), "data:") || strings.Contains(writer.Body.String(), "context_length_exceeded")) {
				t.Fatalf("stream body = %q", writer.Body.String())
			}
			if bodies := router.chatBodies(); !strings.Contains(string(bodies[1]), `"model":"tiered--64k"`) {
				t.Fatalf("the retry did not name the larger tier: %.80s", bodies[1])
			}
		})
	}
}

func TestOverflowIsRetriedExactlyOnce(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	// Both attempts overflow: the first reports a prompt that needs 64k, and the
	// retry reports one that does not fit either.
	router.forceOverflow, router.forcedPrompt = 2, 40000
	server, _ := newTierServer(t, router, nil, model)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 20000, ""), nil)
	if response.Code != http.StatusBadRequest || errorCode(t, response) != "context_length_exceeded" {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	if router.chatCalls.Load() != 2 {
		t.Fatalf("chat calls = %d, want the first attempt and exactly one retry", router.chatCalls.Load())
	}
	unloads := 0
	for _, event := range router.log() {
		if event == "unload" {
			unloads++
		}
	}
	if unloads != 1 {
		t.Fatalf("unloads = %d, want 1: %v", unloads, router.log())
	}
	var raw map[string]map[string]any
	_ = json.Unmarshal(response.Body.Bytes(), &raw)
	if raw["error"]["type"] != "invalid_request_error" || raw["error"]["tier"] != "64k" || raw["error"]["n_ctx"] != float64(65536) || raw["error"]["n_prompt_tokens"] == nil {
		t.Fatalf("overflow body = %s", response.Body.String())
	}
}

func TestManualContextNeverRetries(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 60000, ""), map[string]string{contextHeader: "32k"})
	if response.Code != http.StatusBadRequest || errorCode(t, response) != "context_length_exceeded" {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	if router.chatCalls.Load() != 1 {
		t.Fatalf("a manual request was retried: %d chat calls", router.chatCalls.Load())
	}
	if !strings.Contains(response.Body.String(), `"tier":"32k"`) || !strings.Contains(response.Body.String(), `"n_ctx":32768`) {
		t.Fatalf("body = %s", response.Body.String())
	}
}

func TestKillSwitchNeverRetries(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	router.bytesPerToken = 0.1
	server, _ := newTierServer(t, router, func(cfg *Config) { cfg.ContextAuto = false }, model)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 20000, ""), nil)
	if response.Code != http.StatusBadRequest || router.chatCalls.Load() != 1 {
		t.Fatalf("%d, %d chat calls", response.Code, router.chatCalls.Load())
	}
}

func TestAnthropicRouteSpeaksPromptIsTooLong(t *testing.T) {
	message := func(bytes int) string {
		return fmt.Sprintf(`{"model":"tiered","max_tokens":100,"messages":[{"role":"user","content":%q}]}`, strings.Repeat("x", bytes))
	}
	t.Run("a runtime overflow after the one retry", func(t *testing.T) {
		model := tieredTestModel("tiered", k32, k64, k128)
		router := overflowingRouter(t, model)
		router.forceOverflow, router.forcedPrompt = 2, 40000
		server, _ := newTierServer(t, router, nil, model)
		response := postMessages(t, server, message(20000), nil)
		var body struct {
			Type  string `json:"type"`
			Error struct{ Type, Message string }
		}
		_ = json.Unmarshal(response.Body.Bytes(), &body)
		if response.Code != http.StatusBadRequest || body.Type != "error" || body.Error.Type != "invalid_request_error" ||
			!strings.HasPrefix(body.Error.Message, "prompt is too long: ") || !strings.HasSuffix(body.Error.Message, " tokens > 65536 maximum") {
			t.Fatalf("%d %s", response.Code, response.Body.String())
		}
		if router.chatCalls.Load() != 2 {
			t.Fatalf("chat calls = %d", router.chatCalls.Load())
		}
	})
	t.Run("an estimate that cannot fit the ceiling is refused before the queue", func(t *testing.T) {
		model := tieredTestModel("tiered", k32, k64, k128)
		router := newFakeRouter(t, model)
		server, _ := newTierServer(t, router, nil, model)
		release, err := server.gate.acquire(context.Background())
		if err != nil {
			t.Fatal(err)
		}
		defer release()
		response := postMessages(t, server, message(900000), nil)
		var refusal struct{ Error struct{ Message string } }
		_ = json.Unmarshal(response.Body.Bytes(), &refusal)
		if response.Code != http.StatusBadRequest || !strings.HasPrefix(refusal.Error.Message, "prompt is too long: ") || !strings.HasSuffix(refusal.Error.Message, " tokens > 131072 maximum") {
			t.Fatalf("%d %s", response.Code, response.Body.String())
		}
		if len(router.log()) != 0 {
			t.Fatalf("router saw %v", router.log())
		}
	})
	t.Run("a larger tier answers and the headers say so", func(t *testing.T) {
		model := tieredTestModel("tiered", k32, k64, k128)
		router := overflowingRouter(t, model)
		server, _ := newTierServer(t, router, nil, model)
		response := postMessages(t, server, message(60000), nil)
		if response.Code != http.StatusOK || contextHeaders(response) != "64k/65536/retry-grow" {
			t.Fatalf("%d %s %s", response.Code, contextHeaders(response), response.Body.String())
		}
	})
}

func TestOverflowAnswersBeforeTheQueueWhenNothingCouldHoldIt(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	release, err := server.gate.acquire(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	defer release()
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 900000, ""), nil)
	if response.Code != http.StatusBadRequest || errorCode(t, response) != "context_length_exceeded" {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	if !strings.Contains(response.Body.String(), `"n_ctx":131072`) || !strings.Contains(response.Body.String(), `"tier":"128k"`) {
		t.Fatalf("body = %s", response.Body.String())
	}
	if server.gate.snapshot().Queued != 0 {
		t.Fatal("the refused request queued")
	}
}

// ---------------------------------------------------------------- the gate

func waitFor(t *testing.T, what string, condition func() bool) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for !condition() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out waiting for %s", what)
		}
		time.Sleep(2 * time.Millisecond)
	}
}

func TestGateKeepsTheSlotAndFIFOOrderDuringAColdLoad(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	router.healthEntered = make(chan string, 4)
	router.healthRelease = make(chan struct{})
	server, _ := newTierServer(t, router, nil, model)

	var wg sync.WaitGroup
	results := make([]*httptest.ResponseRecorder, 2)
	start := func(index int, label string) {
		wg.Add(1)
		go func() {
			defer wg.Done()
			results[index] = post(t, server, "/v1/chat/completions", promptBody("tiered", 4000, ""), map[string]string{clientHeader: label})
		}()
	}
	start(0, "first")
	<-router.healthEntered
	// The first request is loading inside its slot.
	snapshot := server.gate.snapshot()
	if snapshot.Active != 1 || snapshot.Reloading == nil || snapshot.Reloading.Model != "tiered" ||
		snapshot.Reloading.Tier != "32k" || snapshot.Reloading.Reason != "cold" {
		t.Fatalf("gate during the load = %+v reloading=%+v", snapshot, snapshot.Reloading)
	}
	var status struct {
		Gate struct {
			Reloading map[string]any `json:"reloading"`
		} `json:"gate"`
	}
	_ = json.Unmarshal(controlRequest(t, server.ControlHandler(), http.MethodGet, "/api/v1/status", nil).Body.Bytes(), &status)
	if status.Gate.Reloading["reason"] != "cold" || status.Gate.Reloading["tier"] != "32k" || status.Gate.Reloading["model"] != "tiered" || status.Gate.Reloading["since_ms"] == nil {
		t.Fatalf("status gate.reloading = %v", status.Gate.Reloading)
	}
	start(1, "second")
	waitFor(t, "the second request to queue", func() bool { return server.gate.snapshot().Queued == 1 })
	if router.chatCalls.Load() != 0 {
		t.Fatal("a request ran while the first one was still loading")
	}
	close(router.healthRelease)
	wg.Wait()
	for index, result := range results {
		if result.Code != http.StatusOK {
			t.Fatalf("request %d: %d %s", index, result.Code, result.Body.String())
		}
	}
	if got := fmt.Sprint(router.log()); got != "[load:tiered--32k chat:tiered--32k chat:tiered--32k]" {
		t.Fatalf("router saw %s", got)
	}
	if snapshot := server.gate.snapshot(); snapshot.Reloading != nil || snapshot.Active != 0 {
		t.Fatalf("gate after = %+v", snapshot)
	}
}

func TestGateHoldsTheSlotThroughAnOverflowRetryReload(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	router.healthEntered = make(chan string, 8)
	router.healthRelease = make(chan struct{}, 8)
	server, _ := newTierServer(t, router, nil, model)

	var wg sync.WaitGroup
	results := make([]*httptest.ResponseRecorder, 2)
	wg.Add(1)
	go func() {
		defer wg.Done()
		results[0] = post(t, server, "/v1/chat/completions", promptBody("tiered", 60000, ""), nil)
	}()
	router.healthRelease <- struct{}{}
	if key := <-router.healthEntered; key != "tiered--32k" {
		t.Fatalf("first load = %s", key)
	}
	// The first attempt overflows, the edge unloads and starts the retry load,
	// which the test holds.
	if key := <-router.healthEntered; key != "tiered--64k" {
		t.Fatalf("retry load = %s", key)
	}
	snapshot := server.gate.snapshot()
	if snapshot.Reloading == nil || snapshot.Reloading.Reason != "retry-grow" || snapshot.Reloading.Tier != "64k" || snapshot.Active != 1 {
		t.Fatalf("gate during the retry load = %+v reloading=%+v", snapshot, snapshot.Reloading)
	}
	wg.Add(1)
	go func() {
		defer wg.Done()
		results[1] = post(t, server, "/v1/chat/completions", promptBody("tiered", 100, ""), nil)
	}()
	waitFor(t, "the second request to queue", func() bool { return server.gate.snapshot().Queued == 1 })
	router.healthRelease <- struct{}{}
	wg.Wait()
	for index, result := range results {
		if result.Code != http.StatusOK {
			t.Fatalf("request %d: %d %s", index, result.Code, result.Body.String())
		}
	}
	// The queued request ran only after the retried one finished, on the tier
	// the retry loaded.
	want := "[load:tiered--32k chat:tiered--32k unload load:tiered--64k chat:tiered--64k chat:tiered--64k]"
	if got := fmt.Sprint(router.log()); got != want {
		t.Fatalf("router saw %s\nwant %s", got, want)
	}
	if got := contextHeaders(results[1]); got != "64k/65536/none" {
		t.Fatalf("the queued request headers = %s", got)
	}
}

// ---------------------------------------------------------------- admission

func TestGrowthIsRefusedBeforeUnloadingWhenTheLargerTierCannotFit(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	router.setRunning("tiered--32k")
	// The 128k tier needs 6+2+4 = 12 GiB of commit; the 32k process gives back
	// 6.5 of its own. Headroom 6 plus 6.5 reclaimed is 12.5 for 64k and not for
	// 128k, so growing must be decided without touching the router.
	server.memoryStatus = fixedMemory(4, 64)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 400000, ""), nil)
	if response.Code != http.StatusServiceUnavailable || errorCode(t, response) != "insufficient_capacity" {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	for _, event := range router.log() {
		if event == "unload" {
			t.Fatalf("the outgoing tier was unloaded for a growth that could not be admitted: %v", router.log())
		}
	}
}

func TestRefusedTierFallsBackToTheNextSmallerThatStillFits(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	// Resources: 32k commit 6.5, 64k 7, 128k 8; required = commit + 4 reserve.
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	// A cold request sized for 128k first, then headroom that admits 64k only.
	server.memoryStatus = fixedMemory(11.5, 64)
	// 70000 bytes: mid 23333, hi 30333+100 → cold margin 37900 → 64k wanted.
	// Admit only 32k by shrinking headroom further so the fallback matters.
	server.memoryStatus = fixedMemory(10.6, 64)
	response := post(t, server, "/v1/chat/completions", promptBody("tiered", 70000, ""), nil)
	if response.Code != http.StatusOK {
		t.Fatalf("%d %s", response.Code, response.Body.String())
	}
	if got := contextHeaders(response); got != "32k/32768/cold" {
		t.Fatalf("headers = %s, want the largest tier that is admitted and still holds the prompt", got)
	}
}

func TestCapacityCreditsTheLoadedTierNotTheModelsLargestOne(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	other := tieredTestModel("other", k32, k128)
	// other@128k needs 8+4 = 12 GiB. With 5 GiB free, tiered@32k (6.5) leaves
	// 5+6.5-0 reclaimable... the point: crediting tiered's largest tier (8) would
	// admit it, crediting its loaded 32k tier (6.5) must not.
	running := map[string]string{"tiered": "ready"}
	loaded := map[string]string{"tiered": "32k"}
	memory := memorySnapshot{CommitGiB: 5, PhysicalGiB: 64}
	view := other.viewOf(other.tierNamed(t, "128k"))
	status := capacityFromTiers(view, []Model{model, other}, running, loaded, nil, memory, nil)
	if status.Available {
		t.Fatalf("admitted on credit the loaded tier does not hold: %+v", status)
	}
	if status.ReclaimableCommitGiB == nil || *status.ReclaimableCommitGiB != 6.5 {
		t.Fatalf("reclaimable = %v, want the loaded 32k tier's 6.5 GiB", status.ReclaimableCommitGiB)
	}
	loaded["tiered"] = "128k"
	status = capacityFromTiers(view, []Model{model, other}, running, loaded, nil, memory, nil)
	if !status.Available || *status.ReclaimableCommitGiB != 8 {
		t.Fatalf("with the 128k tier loaded: %+v", status)
	}
}

func TestSameModelDifferentTierIsAReloadNotAlreadyRunning(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64)
	running := map[string]string{"tiered": "ready"}
	loaded := map[string]string{"tiered": "32k"}
	memory := memorySnapshot{CommitGiB: 5, PhysicalGiB: 64}
	same := capacityFromTiers(model.viewOf(model.tierNamed(t, "32k")), []Model{model}, running, loaded, nil, memory, nil)
	if !same.ModelRunning || !same.Available {
		t.Fatalf("the loaded tier is running: %+v", same)
	}
	bigger := capacityFromTiers(model.viewOf(model.tierNamed(t, "64k")), []Model{model}, running, loaded, nil, memory, nil)
	if bigger.ModelRunning {
		t.Fatalf("a different tier of the same model was reported as already running: %+v", bigger)
	}
	// 64k needs 7+4; 5 headroom + 6.5 reclaimed from its own 32k process fits.
	if !bigger.Available || bigger.ReclaimableCommitGiB == nil || *bigger.ReclaimableCommitGiB != 6.5 {
		t.Fatalf("growing credits the process it replaces: %+v", bigger)
	}
}

// ---------------------------------------------------------------- admin

func TestModelControlActsOnTheTierKeys(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)

	if r := controlRequest(t, server.ControlHandler(), http.MethodPost, "/api/v1/models/tiered:load", nil); r.Code != http.StatusOK {
		t.Fatalf("load: %d %s", r.Code, r.Body.String())
	}
	// Not running: it is the ceiling tier that loads, which is what loading a
	// model was before tiers.
	if got := fmt.Sprint(router.log()); got != "[load:tiered--128k]" {
		t.Fatalf("router saw %s", got)
	}
	router.setRunning("tiered--64k")
	if r := controlRequest(t, server.ControlHandler(), http.MethodPost, "/api/v1/models/tiered:switch", nil); r.Code != http.StatusOK {
		t.Fatalf("switch: %d %s", r.Code, r.Body.String())
	}
	if got := fmt.Sprint(router.log()); got != "[load:tiered--128k load:tiered--64k]" {
		t.Fatalf("a switch to the loaded model must keep its tier: %s", got)
	}
	if r := controlRequest(t, server.ControlHandler(), http.MethodPost, "/api/v1/models/tiered:unload", nil); r.Code != http.StatusOK {
		t.Fatalf("unload: %d %s", r.Code, r.Body.String())
	}
	if got := router.log()[len(router.log())-1]; got != "unload:tiered--64k" {
		t.Fatalf("unload went to %s", got)
	}
}

// ---------------------------------------------------------------- metrics

func TestMetricsCountReloadsByReasonAndTier(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	post(t, server, "/v1/chat/completions", promptBody("tiered", 60000, ""), nil) // cold 32k, then retry-grow 64k
	post(t, server, "/v1/chat/completions", promptBody("tiered", 400000, ""), nil)
	text := controlRequest(t, server.ControlHandler(), http.MethodGet, "/metrics", nil).Body.String()
	for _, want := range []string{
		`cia_edge_context_reloads_total{reason="cold",tier="32k"} 1`,
		`cia_edge_context_reloads_total{reason="retry-grow",tier="64k"} 1`,
		`cia_edge_context_retries_total 1`,
		`cia_edge_context_reloads_total{reason="grow",tier="128k"} 1`,
		`cia_edge_context_reload_seconds_count 3`,
		`cia_edge_context_overflows_total`,
		`cia_edge_sampling_dropped_total 0`,
	} {
		if !strings.Contains(text, want) {
			t.Errorf("metrics lack %q:\n%s", want, text)
		}
	}
}

// The bytes-per-token ratio is learned from the runtime's own usage.
func TestRatioIsLearnedFromRuntimeUsage(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := newFakeRouter(t, model)
	router.bytesPerToken = 5
	server, _ := newTierServer(t, router, nil, model)
	for i := 0; i < 10; i++ {
		post(t, server, "/v1/chat/completions", promptBody("tiered", 10000, ""), nil)
	}
	if got := server.estimator.ratio("tiered"); got < 4.5 || got > 5 {
		t.Fatalf("learned ratio = %v, want it near 5", got)
	}
}

// A photo in the history is not a prompt of a million tokens (2026-12-10): it
// is priced as one image, so the request goes to the smallest tier instead of
// being refused, and it teaches the ratio nothing.
func TestImagesArePricedAsImagesNotAsText(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	model.Capabilities.Vision = true
	router := newFakeRouter(t, model)
	// the runtime counts an image as a few tokens, not as its base64
	router.bytesPerToken = 1000
	server, _ := newTierServer(t, router, nil, model)
	photo := "data:image/png;base64," + strings.Repeat("A", 900000)
	body := fmt.Sprintf(`{"model":"tiered","max_tokens":100,"messages":[`+
		`{"role":"user","content":[{"type":"image_url","image_url":{"url":%q}},{"type":"text","text":"quem é?"}]},`+
		`{"role":"assistant","content":"uma personagem"},{"role":"user","content":"e agora?"}]}`, photo)
	response := post(t, server, "/v1/chat/completions", body, nil)
	if response.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", response.Code, response.Body.String())
	}
	if got := contextHeaders(response); got != "32k/32768/cold" {
		t.Fatalf("headers = %s, want 32k/32768/cold", got)
	}
	if got := server.estimator.ratio("tiered"); got != seedBytesPerToken {
		t.Fatalf("a request with an image moved the ratio to %v", got)
	}
}

// imagesBody is a request with n tiny image parts and a short question.
func imagesBody(model string, n int) string {
	parts := ""
	for i := 0; i < n; i++ {
		parts += `{"type":"image_url","image_url":{"url":"data:image/png;base64,AAAA"}},`
	}
	return fmt.Sprintf(`{"model":%q,"max_tokens":100,"messages":[{"role":"user","content":[%s{"type":"text","text":"o que ha nas fotos?"}]}]}`, model, parts)
}

// A model that states image_tokens is priced by it: sixteen frames at 320 stay
// inside the 32k tier already loaded, with no reload; the same request on a
// model without the field is priced at defaultImageTokens, does not fit, and
// grows the tier.
func TestImageTokensProfileKeepsTheLoadedTier(t *testing.T) {
	const images = 16
	cheap := tieredTestModel("cheap", k32, k64, k128)
	cheap.Capabilities.Vision = true
	imageTokens := 320
	cheap.Profile.ImageTokens = &imageTokens
	plain := tieredTestModel("plain", k32, k64, k128)
	plain.Capabilities.Vision = true

	cheapRouter := newFakeRouter(t, cheap)
	cheapServer, _ := newTierServer(t, cheapRouter, nil, cheap)
	cheapRouter.setRunning("cheap--32k")
	response := post(t, cheapServer, "/v1/chat/completions", imagesBody("cheap", images), nil)
	if response.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", response.Code, response.Body.String())
	}
	if got := contextHeaders(response); got != "32k/32768/none" {
		t.Fatalf("headers = %s, want 32k/32768/none", got)
	}
	if got := fmt.Sprint(cheapRouter.log()); got != "[chat:cheap--32k]" {
		t.Fatalf("router saw %s, want no reload", got)
	}

	plainRouter := newFakeRouter(t, plain)
	plainServer, _ := newTierServer(t, plainRouter, nil, plain)
	plainRouter.setRunning("plain--32k")
	response = post(t, plainServer, "/v1/chat/completions", imagesBody("plain", images), nil)
	if response.Code != http.StatusOK {
		t.Fatalf("status = %d: %s", response.Code, response.Body.String())
	}
	if got := contextHeaders(response); got != "64k/65536/grow" {
		t.Fatalf("headers = %s, want 64k/65536/grow (%d images x %d default)", got, images, defaultImageTokens)
	}
}

func TestImageTokensDefaultAndProfile(t *testing.T) {
	if got := (Model{}).imageTokens(); got != defaultImageTokens || defaultImageTokens != 2048 {
		t.Fatalf("default = %d", got)
	}
	n := 320
	m := Model{}
	m.Profile.ImageTokens = &n
	if got := m.viewOf(Tier{Name: "32k"}).imageTokens(); got != 320 {
		t.Fatalf("a tier view lost image_tokens: %d", got)
	}
}

// A model without tiers loads when its first byte is forwarded, so the reloading
// mark is shown only while the edge can see that load end: a streamed answer
// starts with the first token, a buffered one arrives whole.
func TestUntieredColdLoadIsMarkedOnlyForStreamedRequests(t *testing.T) {
	window := 65536
	maxOutput := 8192
	model := Model{ID: "plain", Object: "model", OwnedBy: "local", State: "candidate", Deployments: []string{"canary"},
		Capabilities: Capabilities{ChatCompletions: true, Streaming: true}, ContextTokens: &window}
	model.Profile.MaxOutputTokens = &maxOutput
	for _, stream := range []bool{true, false} {
		router := newFakeRouter(t, model)
		server, _ := newTierServer(t, router, nil, model)
		var seen atomic.Pointer[reloadingSnapshot]
		router.chatHook = func(key string, call int) { seen.Store(server.gate.snapshot().Reloading) }
		extra := ""
		if stream {
			extra = `"stream":true,`
		}
		post(t, server, "/v1/chat/completions", promptBody("plain", 1000, extra), nil)
		marked := seen.Load()
		if stream != (marked != nil) {
			t.Fatalf("stream=%v: reloading = %+v", stream, marked)
		}
		if stream && (marked.Reason != "cold" || marked.Model != "plain") {
			t.Fatalf("reloading = %+v", marked)
		}
		if server.gate.snapshot().Reloading != nil {
			t.Fatalf("stream=%v: the mark outlived the request", stream)
		}
	}
}

func TestResponsesRouteRetriesAndKeepsItsOwnFields(t *testing.T) {
	model := tieredTestModel("tiered", k32, k64, k128)
	router := overflowingRouter(t, model)
	server, _ := newTierServer(t, router, nil, model)
	body := fmt.Sprintf(`{"model":"tiered","max_output_tokens":100,"input":%q}`, strings.Repeat("x", 60000))
	response := post(t, server, "/v1/responses", body, nil)
	if response.Code != http.StatusOK || contextHeaders(response) != "64k/65536/retry-grow" {
		t.Fatalf("%d %s %s", response.Code, contextHeaders(response), response.Body.String())
	}
	var forwarded map[string]any
	_ = json.Unmarshal(router.chatBodies()[1], &forwarded)
	if forwarded["model"] != "tiered--64k" || forwarded["max_output_tokens"] != float64(100) || forwarded["input"] == nil {
		t.Fatalf("the retried Responses body = %.200s", router.chatBodies()[1])
	}
}
