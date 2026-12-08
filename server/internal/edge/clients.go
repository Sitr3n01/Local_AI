package edge

import (
	"net/http"
	"strings"
	"time"
)

// Client labels. A label names a kind of caller, not a person or a credential.
// It is derived from request metadata the edge already receives, normalized to
// a small safe alphabet, and used for exactly two things: choosing how long a
// queued request may wait, and telling the status endpoint who holds the slot.
const (
	clientHeader = "X-CIA-Client"

	clientEigent        = "eigent"
	clientOpenAIPython  = "openai-python"
	clientClaudeLocal   = "claude-local"
	clientClaudeCode    = "claude-code"
	clientCodex         = "codex"
	clientOpenCode      = "opencode"
	clientMCPInference  = "mcp-inference"
	clientMonitor       = "monitor"
	clientCentralApp    = "ia-sh"
	clientUnknown       = "unknown"
	maxClientLabelBytes = 32
)

// agentClientLabels are the callers that run long agent turns (Eigent's turns
// reach roughly 530 s) and so are allowed the longer queue wait by default.
// openai-python is included because Eigent talks to the edge through the
// OpenAI Python SDK and, unless it sets X-CIA-Client, that is all the edge can
// tell about it. See ADR 0026.
var agentClientLabels = map[string]struct{}{
	clientEigent:       {},
	clientOpenAIPython: {},
}

// clientLabel names the caller of one inference request.
//
// The edge has only two data-plane credentials, so a credential tells apart
// just two worlds: the Anthropic gateway (Claude Local / Claude Code) and
// everything else, which shares the inference token (Eigent, OpenCode, Codex,
// the delegation MCP, the central application). Within that second world the
// only thing a client sends that distinguishes it is its User-Agent. A client
// that wants an exact label can send X-CIA-Client, which wins over the guess.
//
// The label is client-asserted, and the data plane is loopback with a shared
// token, so it is a scheduling hint and never an authorization input.
func clientLabel(r *http.Request, anthropicRoute bool) string {
	if label, ok := explicitClientLabel(r.Header.Get(clientHeader)); ok {
		return label
	}
	userAgent := strings.ToLower(r.Header.Get("User-Agent"))
	if label := labelFromUserAgent(userAgent); label != "" {
		if anthropicRoute && label != clientClaudeCode {
			// The Anthropic route is reachable only with the gateway
			// credential; a stray SDK User-Agent must not reclassify it.
			return clientClaudeLocal
		}
		return label
	}
	if anthropicRoute {
		return clientClaudeLocal
	}
	return clientUnknown
}

func labelFromUserAgent(userAgent string) string {
	switch {
	case userAgent == "":
		return ""
	// Eigent's Codex-subscription path impersonates the Codex CLI and appends
	// "(Eigent)"; test it before the generic Codex match.
	case strings.Contains(userAgent, "eigent"):
		return clientEigent
	case strings.Contains(userAgent, "claude-cli"), strings.Contains(userAgent, "claude-code"):
		return clientClaudeCode
	case strings.Contains(userAgent, "codex"):
		return clientCodex
	case strings.Contains(userAgent, "opencode"):
		return clientOpenCode
	case strings.Contains(userAgent, "cia-mcp-inference"):
		return clientMCPInference
	case strings.Contains(userAgent, "cia-monitor"):
		return clientMonitor
	case strings.Contains(userAgent, "ia-sh"):
		return clientCentralApp
	case strings.Contains(userAgent, "openai/python"), strings.Contains(userAgent, "asyncopenai/python"):
		return clientOpenAIPython
	default:
		return ""
	}
}

// explicitClientLabel accepts a short lowercase token. Anything else is
// ignored rather than sanitized into something that looks deliberate.
func explicitClientLabel(value string) (string, bool) {
	value = strings.ToLower(strings.TrimSpace(value))
	if value == "" || len(value) > maxClientLabelBytes {
		return "", false
	}
	for index := 0; index < len(value); index++ {
		character := value[index]
		switch {
		case character >= 'a' && character <= 'z', character >= '0' && character <= '9':
		case index > 0 && (character == '-' || character == '.' || character == '_'):
		default:
			return "", false
		}
	}
	return value, true
}

// clientWaits resolves how long a queued request of each client may wait.
type clientWaits struct {
	interactive time.Duration
	agent       time.Duration
	overrides   map[string]time.Duration
}

func (c clientWaits) forClient(label string) time.Duration {
	if wait, ok := c.overrides[label]; ok && wait > 0 {
		return wait
	}
	if _, ok := agentClientLabels[label]; ok && c.agent > 0 {
		return c.agent
	}
	return c.interactive
}

// newGateFromConfig builds the gate with the per-client wait limits the
// configuration names.
func newGateFromConfig(cfg Config) *gate {
	g := newGate(cfg.MaxActive, cfg.MaxQueue, cfg.QueueWait)
	g.waits = clientWaits{interactive: cfg.QueueWait, agent: cfg.QueueWaitAgent, overrides: cfg.ClientQueueWait}
	return g
}
