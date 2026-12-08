package edge

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"mime"
	"net/http"
	"net/url"
	"strings"
	"time"
)

// Rotas por modelo da porta de dados. Nenhuma delas entra na fila, pega a vaga
// nem carrega um modelo: falam só com um llama-server que o llama-swap já
// mantém pronto, pelo /upstream/<modelo>/ dele.
const (
	modelPropsPrefix = "/v1/models/"
	modelPropsSuffix = "/props"
	// modelPropsRoute é o nome da rota nos eventos: o id do modelo não entra.
	modelPropsRoute = "/v1/models/:props"

	maxControlBodyBytes = 16 << 10
	maxControlIDLength  = 256
	maxPropsBytes       = 4 << 20
	// modelRouteTimeout limita cada chamada ao llama-server. As duas rotas são
	// respostas curtas; a espera longa é a da geração, que não passa por aqui.
	modelRouteTimeout = 15 * time.Second
	// reasoningEndAction é a única ação repassada: o edge não é um túnel para
	// qualquer controle do llama-server.
	reasoningEndAction = "reasoning_end"
)

// parseModelPropsPath reconhece /v1/models/{id}/props. O id é lido do caminho
// ainda escapado, como nas rotas administrativas.
func parseModelPropsPath(escapedPath string) (modelID string, matched bool, err error) {
	if !strings.HasPrefix(escapedPath, modelPropsPrefix) || !strings.HasSuffix(escapedPath, modelPropsSuffix) {
		return "", false, nil
	}
	if len(escapedPath) < len(modelPropsPrefix)+len(modelPropsSuffix) {
		return "", false, nil
	}
	escapedID := strings.TrimSuffix(strings.TrimPrefix(escapedPath, modelPropsPrefix), modelPropsSuffix)
	id, unescapeErr := url.PathUnescape(escapedID)
	if unescapeErr != nil || id == "" || strings.Contains(id, "/") {
		return "", true, errors.New("model ID is invalid")
	}
	return id, true, nil
}

func isModelPropsPath(path string) bool {
	return strings.HasPrefix(path, modelPropsPrefix) && strings.HasSuffix(path, modelPropsSuffix)
}

// handleModelProps devolve o /props do llama-server do modelo, só se ele já
// estiver carregado.
func (s *Server) handleModelProps(w http.ResponseWriter, r *http.Request, modelID string) {
	if _, ok := s.modelByID(modelID); !ok {
		s.writeError(w, http.StatusNotFound, "model_not_found", "modelo não disponível", "model")
		return
	}
	ctx, cancel := context.WithTimeout(r.Context(), modelRouteTimeout)
	defer cancel()
	if failure := s.requireModelReady(ctx, modelID); failure != nil {
		s.writeError(w, failure.Status, failure.Code, failure.Message, failure.Param)
		return
	}
	response, err := s.callModel(ctx, http.MethodGet, modelID, "/props", nil)
	if err != nil {
		s.metrics.upstreamFailures.Add(1)
		s.writeError(w, http.StatusServiceUnavailable, "upstream_unavailable", "o modelo não respondeu", "")
		return
	}
	defer response.Body.Close()
	s.relayModelResponse(w, response, maxPropsBytes, dropModelPath)
}

// dropModelPath tira de um /props o caminho do arquivo de pesos: ele identifica
// a máquina, e o edge não publica caminhos (o status também os omite).
func dropModelPath(body []byte) ([]byte, error) {
	var props map[string]json.RawMessage
	if err := json.Unmarshal(body, &props); err != nil || props == nil {
		return nil, errors.New("resposta de /props inválida")
	}
	delete(props, "model_path")
	return json.Marshal(props)
}

// handleReasoningControl repassa o pedido para encerrar o raciocínio da
// resposta que já está com a vaga. Não passa pela fila: quem controla já tem a
// vaga, e esperar por ela seria esperar o fim da própria resposta.
func (s *Server) handleReasoningControl(w http.ResponseWriter, r *http.Request) {
	if contentType := r.Header.Get("Content-Type"); contentType != "" {
		mediaType, _, err := mime.ParseMediaType(contentType)
		if err != nil || !strings.EqualFold(mediaType, "application/json") {
			s.writeError(w, http.StatusUnsupportedMediaType, "unsupported_media_type", "Content-Type deve ser application/json", "")
			return
		}
	}
	raw, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxControlBodyBytes))
	if err != nil {
		var tooLarge *http.MaxBytesError
		if errors.As(err, &tooLarge) {
			s.writeError(w, http.StatusRequestEntityTooLarge, "request_too_large", "corpo grande demais", "")
			return
		}
		s.writeError(w, http.StatusBadRequest, "invalid_request", "não foi possível ler o corpo", "")
		return
	}
	var fields map[string]json.RawMessage
	if json.Unmarshal(raw, &fields) != nil || fields == nil {
		s.writeError(w, http.StatusBadRequest, "invalid_json", "o corpo deve ser um objeto JSON", "")
		return
	}
	action, ok := stringField(fields, "action")
	if !ok || action != reasoningEndAction {
		s.writeError(w, http.StatusBadRequest, "unsupported_feature", "a única ação aceita é reasoning_end", "action")
		return
	}
	completionID, ok := stringField(fields, "id")
	if !ok || len(completionID) > maxControlIDLength {
		s.writeError(w, http.StatusBadRequest, "invalid_request", "id da resposta em andamento é obrigatório", "id")
		return
	}
	modelID, _ := stringField(fields, "model")
	if modelID == "" {
		// Sem "model", vale o modelo do pedido que está com a vaga.
		if modelID = s.inference.liveModel(); modelID == "" {
			s.writeError(w, http.StatusConflict, "no_active_response", "não há resposta em andamento para controlar", "")
			return
		}
	}
	model, known := s.modelByID(modelID)
	if !known {
		s.writeError(w, http.StatusNotFound, "model_not_found", "modelo não disponível", "model")
		return
	}
	if !model.Capabilities.ReasoningControl {
		s.writeError(w, http.StatusNotImplemented, "unsupported_feature", "o runtime deste modelo não oferece o controle do raciocínio", "model")
		return
	}

	ctx, cancel := context.WithTimeout(r.Context(), modelRouteTimeout)
	defer cancel()
	if failure := s.requireModelReady(ctx, modelID); failure != nil {
		s.writeError(w, failure.Status, failure.Code, failure.Message, failure.Param)
		return
	}
	// O llama-server não precisa do "model", que existe só para o roteamento.
	forward, err := json.Marshal(map[string]string{"action": action, "id": completionID})
	if err != nil {
		s.writeError(w, http.StatusInternalServerError, "internal_error", "falha ao montar o pedido", "")
		return
	}
	response, err := s.callModel(ctx, http.MethodPost, modelID, reasoningControlRoute, forward)
	if err != nil {
		s.metrics.upstreamFailures.Add(1)
		s.writeError(w, http.StatusServiceUnavailable, "upstream_unavailable", "o modelo não respondeu", "")
		return
	}
	defer response.Body.Close()
	s.relayModelResponse(w, response, maxControlBodyBytes, nil)
}

func stringField(fields map[string]json.RawMessage, name string) (string, bool) {
	raw, present := fields[name]
	if !present {
		return "", false
	}
	var value string
	if json.Unmarshal(raw, &value) != nil || strings.TrimSpace(value) == "" {
		return "", false
	}
	return value, true
}

// requireModelReady confere no llama-swap, sem carregar nada, que o modelo já
// está pronto. Tocar em /upstream/<modelo>/ de um modelo parado o carregaria
// (e descarregaria o que estivesse rodando), então esta checagem vem antes.
func (s *Server) requireModelReady(ctx context.Context, modelID string) *payloadError {
	running, err := s.runningModels(ctx)
	if err != nil {
		s.metrics.upstreamFailures.Add(1)
		return &payloadError{Status: http.StatusServiceUnavailable, Code: "upstream_unavailable", Message: "não foi possível consultar o roteador"}
	}
	state, loaded := running[modelID]
	switch {
	case !loaded:
		return &payloadError{Status: http.StatusConflict, Code: "model_not_running", Message: "o modelo não está carregado; esta rota nunca carrega um modelo", Param: "model"}
	case state != "ready":
		return &payloadError{Status: http.StatusConflict, Code: "model_not_running", Message: "o modelo ainda não está pronto (estado: " + processState(state, true) + ")", Param: "model"}
	}
	return nil
}

// callModel chama uma rota do llama-server do modelo pelo /upstream do
// llama-swap, com a credencial do roteador.
func (s *Server) callModel(ctx context.Context, method, modelID, route string, body []byte) (*http.Response, error) {
	target := strings.TrimSuffix(s.cfg.UpstreamURL, "/") + "/upstream/" + url.PathEscape(modelID) + route
	var reader io.Reader
	if body != nil {
		reader = bytes.NewReader(body)
	}
	request, err := http.NewRequestWithContext(ctx, method, target, reader)
	if err != nil {
		return nil, err
	}
	request.Header.Set("Accept", "application/json")
	request.Header.Set("User-Agent", "cia-edge/"+s.cfg.Version)
	if body != nil {
		request.Header.Set("Content-Type", "application/json")
	}
	if s.cfg.RouterToken != "" {
		request.Header.Set("Authorization", "Bearer "+s.cfg.RouterToken)
	}
	return s.client.Do(request)
}

// relayModelResponse devolve a resposta do llama-server como veio quando é
// JSON: sucesso, ou um erro dele com o formato {"error":{...}}. Qualquer outra
// coisa (texto do llama-swap, recusa de credencial do roteador) vira um erro do
// próprio edge, para o cliente nunca ver detalhes do roteador.
func (s *Server) relayModelResponse(w http.ResponseWriter, response *http.Response, limit int64, transform func([]byte) ([]byte, error)) {
	data, err := io.ReadAll(io.LimitReader(response.Body, limit+1))
	if err != nil || int64(len(data)) > limit {
		s.metrics.upstreamFailures.Add(1)
		s.writeError(w, http.StatusBadGateway, "upstream_invalid", "resposta do modelo inválida", "")
		return
	}
	switch {
	case response.StatusCode == http.StatusUnauthorized || response.StatusCode == http.StatusForbidden:
		s.metrics.upstreamFailures.Add(1)
		s.writeError(w, http.StatusServiceUnavailable, "upstream_unavailable", "o roteador recusou a chamada", "")
		return
	case response.StatusCode >= 200 && response.StatusCode < 300:
		if transform != nil {
			if data, err = transform(data); err != nil {
				s.metrics.upstreamFailures.Add(1)
				s.writeError(w, http.StatusBadGateway, "upstream_invalid", "resposta do modelo inválida", "")
				return
			}
		}
	case !jsonErrorBody(data):
		s.metrics.upstreamFailures.Add(1)
		s.writeError(w, http.StatusBadGateway, "upstream_invalid", "o modelo respondeu sem o formato esperado", "")
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "no-store")
	w.WriteHeader(response.StatusCode)
	_, _ = w.Write(data)
}

// jsonErrorBody diz se o corpo é um objeto JSON com o campo "error".
func jsonErrorBody(data []byte) bool {
	var payload map[string]json.RawMessage
	if json.Unmarshal(data, &payload) != nil {
		return false
	}
	_, present := payload["error"]
	return present
}
