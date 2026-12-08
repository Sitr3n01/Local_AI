package edge

import (
	"bytes"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

const (
	controlModelID   = "local-coding"
	plainModelID     = "plain-runtime"
	controlTestChat  = "chatcmpl-AbC123xyz"
	propsTestPayload = `{"model_path":"C:\\IA\\models\\secret-name.gguf","n_ctx":32768,"modalities":{"vision":false},"build_info":"b12973"}`
)

// fakeSwap imita o llama-swap e o llama-server por trás dele: /running, as
// rotas de /upstream/<modelo>/ e uma conclusão em streaming que só termina
// quando o teste libera.
type fakeSwap struct {
	mu        sync.Mutex
	state     string // estado do modelo em /running; "" = nada carregado
	upstream  []string
	authority map[string]string
	bodies    map[string][]byte
	statuses  map[string]int
	replies   map[string]string
	release   chan struct{}
	streaming atomic.Int64
}

func newFakeSwap(state string) *fakeSwap {
	return &fakeSwap{
		state:     state,
		authority: map[string]string{},
		bodies:    map[string][]byte{},
		statuses:  map[string]int{},
		replies:   map[string]string{},
		release:   make(chan struct{}),
	}
}

func (f *fakeSwap) touched() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.upstream...)
}

func (f *fakeSwap) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	f.mu.Lock()
	state := f.state
	f.mu.Unlock()
	switch {
	case r.URL.Path == "/running":
		w.Header().Set("Content-Type", "application/json")
		if state == "" {
			_, _ = io.WriteString(w, `{"running":[]}`)
			return
		}
		_, _ = io.WriteString(w, `{"running":[{"model":"`+controlModelID+`","state":"`+state+`"}]}`)
	case strings.HasPrefix(r.URL.Path, "/upstream/"):
		body, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.upstream = append(f.upstream, r.Method+" "+r.URL.Path)
		f.authority[r.URL.Path] = r.Header.Get("Authorization")
		f.bodies[r.URL.Path] = body
		status, reply := f.statuses[r.URL.Path], f.replies[r.URL.Path]
		f.mu.Unlock()
		if status == 0 {
			status = http.StatusOK
		}
		if reply == "" {
			switch {
			case strings.HasSuffix(r.URL.Path, "/props"):
				reply = propsTestPayload
			default:
				reply = `{"success":true}`
			}
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		_, _ = io.WriteString(w, reply)
	case r.URL.Path == "/v1/chat/completions":
		body, _ := io.ReadAll(r.Body)
		f.mu.Lock()
		f.bodies[r.URL.Path] = body
		f.mu.Unlock()
		w.Header().Set("Content-Type", "text/event-stream")
		_, _ = io.WriteString(w, `data: {"id":"`+controlTestChat+`","object":"chat.completion.chunk","choices":[{"delta":{"reasoning_content":"hm"}}]}`+"\n\n")
		w.(http.Flusher).Flush()
		f.streaming.Add(1)
		select {
		case <-f.release:
		case <-r.Context().Done():
		}
		_, _ = io.WriteString(w, `data: {"id":"`+controlTestChat+`","object":"chat.completion.chunk","choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]}`+"\n\n")
		_, _ = io.WriteString(w, "data: [DONE]\n\n")
	default:
		w.WriteHeader(http.StatusNotFound)
	}
}

// newModelRoutesServer monta um edge com dois modelos: um com a rota de
// controle no runtime e outro sem.
func newModelRoutesServer(t *testing.T, swap *fakeSwap) *Server {
	t.Helper()
	backend := httptest.NewServer(swap)
	t.Cleanup(backend.Close)
	cfg := testConfig(backend.URL)
	cfg.Models = []Model{
		{ID: controlModelID, Object: "model", OwnedBy: "local", State: "candidate", Deployments: []string{"canary"},
			Capabilities: Capabilities{ChatCompletions: true, Streaming: true, FunctionCalling: true, ReasoningControl: true}},
		{ID: plainModelID, Object: "model", OwnedBy: "local", State: "candidate", Deployments: []string{"canary"},
			Capabilities: Capabilities{ChatCompletions: true, Streaming: true}},
	}
	cfg.PublicModelID = controlModelID
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	return server
}

func reasoningControlCall(t *testing.T, server *Server, authorization, body string) *httptest.ResponseRecorder {
	t.Helper()
	request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090"+reasoningControlRoute, strings.NewReader(body))
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Content-Type", "application/json")
	if authorization != "" {
		request.Header.Set("Authorization", authorization)
	}
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	return recorder
}

func errorMessage(t *testing.T, recorder *httptest.ResponseRecorder) string {
	t.Helper()
	var response struct {
		Error struct {
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
		t.Fatalf("resposta de erro inválida: %v; corpo=%s", err, recorder.Body.String())
	}
	return response.Error.Message
}

func TestReasoningControlRelaysToTheRunningModelWithTheRouterCredential(t *testing.T) {
	swap := newFakeSwap("ready")
	server := newModelRoutesServer(t, swap)

	recorder := reasoningControlCall(t, server, "Bearer "+testInferenceToken,
		`{"action":"reasoning_end","id":"`+controlTestChat+`","model":"`+controlModelID+`"}`)
	if recorder.Code != http.StatusOK || strings.TrimSpace(recorder.Body.String()) != `{"success":true}` {
		t.Fatalf("controle = %d %s, want 200 {\"success\":true}", recorder.Code, recorder.Body.String())
	}
	path := "/upstream/" + controlModelID + reasoningControlRoute
	if got := swap.touched(); len(got) != 1 || got[0] != "POST "+path {
		t.Fatalf("chamadas ao llama-swap = %v, want só POST %s", got, path)
	}
	if got := swap.authority[path]; got != "Bearer "+testRouterToken {
		t.Fatalf("credencial enviada ao roteador = %q, want a do roteador (nunca a do cliente)", got)
	}
	var forwarded map[string]string
	if err := json.Unmarshal(swap.bodies[path], &forwarded); err != nil {
		t.Fatal(err)
	}
	if forwarded["action"] != "reasoning_end" || forwarded["id"] != controlTestChat {
		t.Fatalf("corpo repassado = %v", forwarded)
	}
	if _, leaked := forwarded["model"]; leaked {
		t.Fatalf("o campo model não deve ir ao llama-server: %v", forwarded)
	}
}

func TestReasoningControlDoesNotWaitForTheSlotAndUsesTheLiveModel(t *testing.T) {
	swap := newFakeSwap("ready")
	server := newModelRoutesServer(t, swap)
	handler := server.DataHandler()

	body := `{"model":"` + controlModelID + `","stream":true,"reasoning_control":true,"messages":[{"role":"user","content":"oi"}],` +
		`"tools":[{"type":"function","function":{"name":"f","parameters":{"type":"object"}}}]}`
	chat := make(chan *httptest.ResponseRecorder, 1)
	go func() { chat <- dataRequest(t, handler, http.MethodPost, "/v1/chat/completions", []byte(body)) }()

	deadline := time.Now().Add(3 * time.Second)
	for swap.streaming.Load() == 0 {
		if time.Now().After(deadline) {
			t.Fatal("a conclusão em streaming nunca começou")
		}
		time.Sleep(5 * time.Millisecond)
	}
	// Quem tem a vaga está gerando; a fila de um cliente novo esgotaria em 100 ms.
	if snapshot := server.gate.snapshot(); snapshot.Active != 1 {
		t.Fatalf("gate = %+v, want a vaga ocupada", snapshot)
	}

	started := time.Now()
	recorder := reasoningControlCall(t, server, "Bearer "+testInferenceToken, `{"action":"reasoning_end","id":"`+controlTestChat+`"}`)
	if recorder.Code != http.StatusOK {
		t.Fatalf("controle sem model = %d %s, want 200 (modelo do pedido em andamento)", recorder.Code, recorder.Body.String())
	}
	if elapsed := time.Since(started); elapsed >= server.cfg.QueueWait {
		t.Fatalf("o controle levou %v: esperou pela vaga", elapsed)
	}
	if snapshot := server.gate.snapshot(); snapshot.Active != 1 || snapshot.Queued != 0 || snapshot.Rejected != 0 || snapshot.TimedOut != 0 {
		t.Fatalf("o controle mexeu na vaga ou na fila: %+v", snapshot)
	}
	if got := swap.touched(); len(got) != 1 || got[0] != "POST /upstream/"+controlModelID+reasoningControlRoute {
		t.Fatalf("chamadas = %v", got)
	}

	close(swap.release)
	response := <-chat
	// O id do stream chega intacto, mesmo no caminho que reescreve as ferramentas,
	// e o campo reasoning_control do cliente chega ao llama-server.
	if got := strings.Count(response.Body.String(), `"id":"`+controlTestChat+`"`); got != 2 {
		t.Fatalf("o id %q apareceu %d vezes no stream, want 2: %s", controlTestChat, got, response.Body.String())
	}
	if !bytes.Contains(swap.bodies["/v1/chat/completions"], []byte(`"reasoning_control":true`)) {
		t.Fatalf("reasoning_control não chegou ao llama-server: %s", swap.bodies["/v1/chat/completions"])
	}
}

func TestReasoningControlNeverLoadsAModel(t *testing.T) {
	for name, state := range map[string]string{"nada carregado": "", "carregando": "starting", "parando": "stopping"} {
		t.Run(name, func(t *testing.T) {
			swap := newFakeSwap(state)
			server := newModelRoutesServer(t, swap)
			recorder := reasoningControlCall(t, server, "Bearer "+testInferenceToken,
				`{"action":"reasoning_end","id":"x","model":"`+controlModelID+`"}`)
			if recorder.Code != http.StatusConflict || errorCode(t, recorder) != "model_not_running" || errorMessage(t, recorder) == "" {
				t.Fatalf("controle = %d %s, want 409 model_not_running", recorder.Code, recorder.Body.String())
			}
			if got := swap.touched(); len(got) != 0 {
				t.Fatalf("o edge tocou em /upstream (carregaria o modelo): %v", got)
			}
		})
	}
}

func TestReasoningControlRefusals(t *testing.T) {
	swap := newFakeSwap("ready")
	server := newModelRoutesServer(t, swap)
	valid := `"action":"reasoning_end","id":"x"`
	cases := []struct {
		name, authorization, body string
		status                    int
		code                      string
	}{
		{"sem credencial", "", `{` + valid + `}`, http.StatusUnauthorized, "invalid_api_key"},
		{"credencial errada", "Bearer " + testAdminToken, `{` + valid + `}`, http.StatusUnauthorized, "invalid_api_key"},
		{"token do gateway Claude", "Bearer " + testClaudeGatewayToken, `{` + valid + `}`, http.StatusUnauthorized, "invalid_api_key"},
		{"modelo desconhecido", "Bearer " + testInferenceToken, `{` + valid + `,"model":"nao-existe"}`, http.StatusNotFound, "model_not_found"},
		{"sem resposta em andamento", "Bearer " + testInferenceToken, `{` + valid + `}`, http.StatusConflict, "no_active_response"},
		{"runtime sem a rota", "Bearer " + testInferenceToken, `{` + valid + `,"model":"` + plainModelID + `"}`, http.StatusNotImplemented, "unsupported_feature"},
		{"outra ação", "Bearer " + testInferenceToken, `{"action":"cancel","id":"x","model":"` + controlModelID + `"}`, http.StatusBadRequest, "unsupported_feature"},
		{"sem id", "Bearer " + testInferenceToken, `{"action":"reasoning_end","model":"` + controlModelID + `"}`, http.StatusBadRequest, "invalid_request"},
		{"não é objeto", "Bearer " + testInferenceToken, `[1]`, http.StatusBadRequest, "invalid_json"},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			recorder := reasoningControlCall(t, server, tc.authorization, tc.body)
			if recorder.Code != tc.status || errorCode(t, recorder) != tc.code {
				t.Fatalf("= %d %s, want %d %s", recorder.Code, recorder.Body.String(), tc.status, tc.code)
			}
		})
	}
	if got := swap.touched(); len(got) != 0 {
		t.Fatalf("pedidos recusados chegaram ao llama-swap: %v", got)
	}

	request := httptest.NewRequest(http.MethodGet, "http://127.0.0.1:8090"+reasoningControlRoute, nil)
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+testInferenceToken)
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusMethodNotAllowed {
		t.Fatalf("GET no controle = %d, want 405", recorder.Code)
	}
}

func TestReasoningControlRelaysRuntimeErrorsAndHidesRouterOnes(t *testing.T) {
	path := "/upstream/" + controlModelID + reasoningControlRoute
	cases := []struct {
		name   string
		status int
		reply  string
		want   int
	}{
		{"erro JSON do llama-server", http.StatusBadRequest, `{"error":{"code":400,"message":"reasoning control not enabled for this completion","type":"invalid_request_error"}}`, http.StatusBadRequest},
		{"roteador recusou a credencial", http.StatusUnauthorized, `{"error":"unauthorized"}`, http.StatusServiceUnavailable},
		{"texto do llama-swap", http.StatusNotFound, "404 page not found", http.StatusBadGateway},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			swap := newFakeSwap("ready")
			swap.statuses[path], swap.replies[path] = tc.status, tc.reply
			server := newModelRoutesServer(t, swap)
			recorder := reasoningControlCall(t, server, "Bearer "+testInferenceToken, `{"action":"reasoning_end","id":"x","model":"`+controlModelID+`"}`)
			if recorder.Code != tc.want || errorMessage(t, recorder) == "" {
				t.Fatalf("= %d %s, want %d com error.message", recorder.Code, recorder.Body.String(), tc.want)
			}
			if tc.want == http.StatusBadRequest && !strings.Contains(recorder.Body.String(), "reasoning control not enabled") {
				t.Fatalf("o erro do llama-server não foi repassado: %s", recorder.Body.String())
			}
		})
	}
}

func propsRequest(t *testing.T, server *Server, method, path, authorization string) *httptest.ResponseRecorder {
	t.Helper()
	request := httptest.NewRequest(method, "http://127.0.0.1:8090"+path, nil)
	request.Host = "127.0.0.1:8090"
	if authorization != "" {
		request.Header.Set("Authorization", authorization)
	}
	recorder := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(recorder, request)
	return recorder
}

func TestModelPropsReturnsTheRuntimePropsWithoutThePathAndLeavesNoActivity(t *testing.T) {
	swap := newFakeSwap("ready")
	server := newModelRoutesServer(t, swap)

	recorder := propsRequest(t, server, http.MethodGet, "/v1/models/"+controlModelID+"/props", "Bearer "+testInferenceToken)
	if recorder.Code != http.StatusOK {
		t.Fatalf("props = %d %s", recorder.Code, recorder.Body.String())
	}
	var props map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &props); err != nil {
		t.Fatal(err)
	}
	if props["n_ctx"] != float64(32768) || props["build_info"] != "b12973" || props["modalities"] == nil {
		t.Fatalf("props perdeu campos do llama-server: %v", props)
	}
	if _, leaked := props["model_path"]; leaked || strings.Contains(recorder.Body.String(), "secret-name") {
		t.Fatalf("o caminho do arquivo de pesos vazou: %s", recorder.Body.String())
	}
	if got := swap.touched(); len(got) != 1 || got[0] != "GET /upstream/"+controlModelID+"/props" {
		t.Fatalf("chamadas = %v", got)
	}
	if got := swap.authority["/upstream/"+controlModelID+"/props"]; got != "Bearer "+testRouterToken {
		t.Fatalf("credencial enviada ao roteador = %q", got)
	}
	// Só leitura: não vira pedido de inferência, não ocupa a vaga e, com sucesso,
	// não enche o registro de eventos (quem consulta pode consultar sempre).
	if live := server.inference.liveModel(); live != "" || len(server.inference.recent) != 0 {
		t.Fatalf("props apareceu como inferência: live=%q recent=%d", live, len(server.inference.recent))
	}
	if snapshot := server.gate.snapshot(); snapshot.Active != 0 || snapshot.Queued != 0 {
		t.Fatalf("gate = %+v", snapshot)
	}
	for _, item := range server.events.recent() {
		if item.Path == modelPropsRoute || strings.Contains(item.Path, controlModelID) {
			t.Fatalf("um props bem-sucedido foi registrado como evento: %+v", item)
		}
	}
}

func TestModelPropsNeverLoadsAndRefusesUnknownOrUnauthenticated(t *testing.T) {
	swap := newFakeSwap("")
	server := newModelRoutesServer(t, swap)
	good := "Bearer " + testInferenceToken

	recorder := propsRequest(t, server, http.MethodGet, "/v1/models/"+controlModelID+"/props", good)
	if recorder.Code != http.StatusConflict || errorCode(t, recorder) != "model_not_running" || errorMessage(t, recorder) == "" {
		t.Fatalf("modelo parado = %d %s, want 409", recorder.Code, recorder.Body.String())
	}
	if recorder := propsRequest(t, server, http.MethodGet, "/v1/models/nao-existe/props", good); recorder.Code != http.StatusNotFound || errorCode(t, recorder) != "model_not_found" {
		t.Fatalf("modelo desconhecido = %d %s, want 404", recorder.Code, recorder.Body.String())
	}
	if recorder := propsRequest(t, server, http.MethodGet, "/v1/models/"+controlModelID+"/props", ""); recorder.Code != http.StatusUnauthorized {
		t.Fatalf("sem credencial = %d, want 401", recorder.Code)
	}
	if recorder := propsRequest(t, server, http.MethodGet, "/v1/models/"+controlModelID+"/props", "Bearer "+testClaudeGatewayToken); recorder.Code != http.StatusUnauthorized {
		t.Fatalf("credencial do gateway Claude = %d, want 401", recorder.Code)
	}
	if recorder := propsRequest(t, server, http.MethodPost, "/v1/models/"+controlModelID+"/props", good); recorder.Code != http.StatusMethodNotAllowed {
		t.Fatalf("POST = %d, want 405", recorder.Code)
	}
	if recorder := propsRequest(t, server, http.MethodGet, "/v1/models//props", good); recorder.Code != http.StatusNotFound {
		t.Fatalf("id vazio = %d, want 404", recorder.Code)
	}
	if recorder := propsRequest(t, server, http.MethodGet, "/v1/models/"+controlModelID+"/props?x=1", good); recorder.Code != http.StatusBadRequest {
		t.Fatalf("query = %d, want 400", recorder.Code)
	}
	if got := swap.touched(); len(got) != 0 {
		t.Fatalf("o edge tocou em /upstream (carregaria o modelo): %v", got)
	}
	// Um erro continua sendo evento, sem o id do modelo na rota.
	var recorded bool
	for _, item := range server.events.recent() {
		if item.Path == modelPropsRoute && item.Status == http.StatusConflict {
			recorded = true
		}
		if strings.Contains(item.Path, controlModelID) {
			t.Fatalf("o id do modelo foi para a rota do evento: %+v", item)
		}
	}
	if !recorded {
		t.Fatal("a recusa do props não foi registrada como evento")
	}
}

func TestModelsAnnouncesReasoningControlOnlyWhereTheRuntimeHasIt(t *testing.T) {
	server := newModelRoutesServer(t, newFakeSwap("ready"))
	recorder := dataRequest(t, server.DataHandler(), http.MethodGet, "/v1/models", nil)
	var payload struct {
		Data []struct {
			ID           string          `json:"id"`
			Capabilities map[string]bool `json:"capabilities"`
		} `json:"data"`
	}
	if err := json.Unmarshal(recorder.Body.Bytes(), &payload); err != nil {
		t.Fatal(err)
	}
	got := map[string]bool{}
	for _, model := range payload.Data {
		got[model.ID] = model.Capabilities["reasoning_control"]
	}
	if !got[controlModelID] || got[plainModelID] {
		t.Fatalf("reasoning_control = %v, want true só em %s", got, controlModelID)
	}

	// O catálogo do Claude Desktop não ganha o campo novo.
	request := httptest.NewRequest(http.MethodGet, "http://127.0.0.1:8090/v1/models", nil)
	request.Host = "127.0.0.1:8090"
	request.Header.Set("Authorization", "Bearer "+testClaudeGatewayToken)
	claude := httptest.NewRecorder()
	server.DataHandler().ServeHTTP(claude, request)
	if claude.Code != http.StatusOK || strings.Contains(claude.Body.String(), "reasoning_control") {
		t.Fatalf("catálogo do Claude = %d %s", claude.Code, claude.Body.String())
	}
}

// -------------------------------------------------- sondagem dos bytes do runtime

func writeRuntimeFiles(t *testing.T, directory string, files map[string]string) string {
	t.Helper()
	if err := os.MkdirAll(directory, 0o755); err != nil {
		t.Fatal(err)
	}
	for name, content := range files {
		if err := os.WriteFile(filepath.Join(directory, name), []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	return filepath.Join(directory, "llama-server.exe")
}

func TestLoadModelsDecidesReasoningControlFromTheRuntimeBytes(t *testing.T) {
	root := t.TempDir()
	newBuild := writeRuntimeFiles(t, filepath.Join(root, "novo"), map[string]string{
		"llama-server.exe":      "MZ-stub",
		"llama-server-impl.dll": "xx\x00" + reasoningControlRoute + "\x00yy",
	})
	oldBuild := writeRuntimeFiles(t, filepath.Join(root, "antigo"), map[string]string{
		"llama-server.exe": "MZ llama-server sem a rota /v1/chat/completions",
		"outro.dll":        reasoningControlRoute, // fora do llama-server*.dll: não conta
	})
	monolith := writeRuntimeFiles(t, filepath.Join(root, "monolito"), map[string]string{
		"llama-server.exe": "MZ" + reasoningControlRoute,
	})
	yamlPath := func(p string) string { return strings.ReplaceAll(p, `\`, `/`) }
	manifest := `provider:
  public_model: com-rota
runtimes:
  - id: rt-novo
    artifact: {path: "` + yamlPath(newBuild) + `"}
  - id: rt-antigo
    artifact: {path: "` + yamlPath(oldBuild) + `"}
  - id: rt-monolito
    artifact: {path: "` + yamlPath(monolith) + `"}
  - id: rt-ausente
    artifact: {path: "` + yamlPath(filepath.Join(root, "nao-existe", "llama-server.exe")) + `"}
  - id: rt-sem-caminho
models:
  - {id: com-rota, state: candidate, deployments: [canary], runtime: rt-novo, capabilities: {reasoning_control: true}}
  - {id: sem-rota, state: candidate, deployments: [canary], runtime: rt-antigo}
  - {id: monolitico, state: candidate, deployments: [canary], runtime: rt-monolito}
  - {id: ausente, state: candidate, deployments: [canary], runtime: rt-ausente}
  - {id: sem-caminho, state: candidate, deployments: [canary], runtime: rt-sem-caminho}
  - {id: sem-runtime, state: candidate, deployments: [canary]}
`
	path := filepath.Join(root, "models.yaml")
	if err := os.WriteFile(path, []byte(manifest), 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]bool{"com-rota": true, "sem-rota": false, "monolitico": true, "ausente": false, "sem-caminho": false, "sem-runtime": false}
	for _, model := range models {
		if model.Capabilities.ReasoningControl != want[model.ID] {
			t.Errorf("%s: reasoning_control = %v, want %v", model.ID, model.Capabilities.ReasoningControl, want[model.ID])
		}
		if model.Runtime.ID != "" && model.Runtime.ReasoningControl != want[model.ID] {
			t.Errorf("%s: runtime.reasoning_control = %v, want %v", model.ID, model.Runtime.ReasoningControl, want[model.ID])
		}
	}
}

func TestManifestCannotDeclareReasoningControl(t *testing.T) {
	// "yaml:\"-\"": o manifesto não afirma o que os bytes do runtime não provam.
	root := t.TempDir()
	path := filepath.Join(root, "models.yaml")
	manifest := `provider:
  public_model: m
models:
  - {id: m, state: candidate, deployments: [canary], capabilities: {reasoning_control: true}}
`
	if err := os.WriteFile(path, []byte(manifest), 0o600); err != nil {
		t.Fatal(err)
	}
	models, _, err := LoadModels(path, "canary")
	if err != nil {
		t.Fatal(err)
	}
	if models[0].Capabilities.ReasoningControl {
		t.Fatal("o manifesto conseguiu declarar reasoning_control")
	}
}

func TestFileContainsFindsTheRouteAcrossBlockBoundaries(t *testing.T) {
	needle := []byte(reasoningControlRoute)
	const block = 1 << 20
	for _, offset := range []int{0, 5, block - len(needle), block - len(needle)/2, block - 1, block, 3*block - 7} {
		data := make([]byte, 3*block+64)
		copy(data[offset:], needle)
		path := filepath.Join(t.TempDir(), "llama-server-impl.dll")
		if err := os.WriteFile(path, data, 0o644); err != nil {
			t.Fatal(err)
		}
		if !fileContains(path, needle) {
			t.Errorf("rota no deslocamento %d não foi achada", offset)
		}
	}
	path := filepath.Join(t.TempDir(), "vazio.dll")
	if err := os.WriteFile(path, make([]byte, 2*block), 0o644); err != nil {
		t.Fatal(err)
	}
	if fileContains(path, needle) || fileContains(t.TempDir(), needle) || fileContains(filepath.Join(t.TempDir(), "x"), needle) {
		t.Fatal("achou a rota onde ela não existe")
	}
}
