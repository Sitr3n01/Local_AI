package edge

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func labelRequest(userAgent, header string) *http.Request {
	request := httptest.NewRequest(http.MethodPost, "http://127.0.0.1:8090/v1/chat/completions", nil)
	if userAgent != "" {
		request.Header.Set("User-Agent", userAgent)
	}
	if header != "" {
		request.Header.Set(clientHeader, header)
	}
	return request
}

func TestClientLabelFromUserAgentAndCredentialRoute(t *testing.T) {
	for _, test := range []struct {
		name           string
		userAgent      string
		header         string
		anthropicRoute bool
		want           string
	}{
		{"openai sdk", "OpenAI/Python 1.99.0", "", false, clientOpenAIPython},
		{"openai async sdk", "AsyncOpenAI/Python 1.99.0", "", false, clientOpenAIPython},
		{"eigent codex path", "codex_cli_rs/0.0.0 (Eigent)", "", false, clientEigent},
		{"codex cli", "codex_cli_rs/0.50.0 (Windows 10.0.26300; x86_64)", "", false, clientCodex},
		{"opencode", "opencode/1.2.3", "", false, clientOpenCode},
		{"delegation mcp", "cia-mcp-inference/dev", "", false, clientMCPInference},
		{"monitor", "cia-monitor", "", false, clientMonitor},
		{"central app", "ia-sh/0.1", "", false, clientCentralApp},
		{"unrecognized", "curl/8.4.0", "", false, clientUnknown},
		{"none", "", "", false, clientUnknown},
		{"claude gateway without agent", "Claude/1.37 Electron/40", "", true, clientClaudeLocal},
		{"claude gateway none", "", "", true, clientClaudeLocal},
		{"claude code cli", "claude-cli/2.1.0 (external, cli)", "", true, clientClaudeCode},
		{"sdk agent on the gateway credential", "OpenAI/Python 1.99.0", "", true, clientClaudeLocal},
		{"explicit header wins", "OpenAI/Python 1.99.0", "Eigent", false, clientEigent},
		{"explicit header wins on the gateway", "Claude/1.37", "ia-sh", true, clientCentralApp},
		{"invalid header ignored", "OpenCode/1", "bad label!", false, clientOpenCode},
		{"header too long ignored", "", strings.Repeat("a", maxClientLabelBytes+1), false, clientUnknown},
		{"header must start alphanumeric", "", "-x", false, clientUnknown},
	} {
		t.Run(test.name, func(t *testing.T) {
			if got := clientLabel(labelRequest(test.userAgent, test.header), test.anthropicRoute); got != test.want {
				t.Fatalf("label = %q, want %q", got, test.want)
			}
		})
	}
}

func TestClientWaitsResolveInteractiveAgentAndOverride(t *testing.T) {
	waits := clientWaits{interactive: 120 * time.Second, agent: 900 * time.Second, overrides: map[string]time.Duration{clientOpenCode: 300 * time.Second, clientEigent: 1200 * time.Second}}
	for label, want := range map[string]time.Duration{
		clientClaudeLocal:  120 * time.Second,
		clientUnknown:      120 * time.Second,
		"":                 120 * time.Second,
		clientOpenAIPython: 900 * time.Second,
		clientOpenCode:     300 * time.Second,
		clientEigent:       1200 * time.Second,
	} {
		if got := waits.forClient(label); got != want {
			t.Errorf("wait for %q = %v, want %v", label, got, want)
		}
	}
}

func TestDefaultConfigKeepsInteractiveAndAgentWaitsApart(t *testing.T) {
	cfg := DefaultConfig()
	if cfg.QueueWait != 120*time.Second || cfg.QueueWaitAgent != 900*time.Second {
		t.Fatalf("defaults = interactive %v, agent %v; want 120s and 900s", cfg.QueueWait, cfg.QueueWaitAgent)
	}
	g := newGateFromConfig(cfg)
	if g.waits.forClient(clientEigent) != 900*time.Second || g.waits.forClient(clientClaudeLocal) != 120*time.Second {
		t.Fatalf("gate waits do not follow the configuration: %+v", g.waits)
	}
	snapshot := g.snapshot()
	if snapshot.WaitSeconds != 120 || snapshot.AgentWaitSeconds != 900 {
		t.Fatalf("snapshot waits = %d / %d", snapshot.WaitSeconds, snapshot.AgentWaitSeconds)
	}
}

func TestConfigFromEnvReadsQueueWaits(t *testing.T) {
	t.Setenv("CIA_INFERENCE_TOKEN", testInferenceToken)
	t.Setenv("CIA_ADMIN_TOKEN", testAdminToken)
	t.Setenv("CIA_EDGE_QUEUE_WAIT", "45s")
	t.Setenv("CIA_EDGE_QUEUE_WAIT_AGENT", "20m")
	t.Setenv("CIA_EDGE_QUEUE_WAIT_CLIENTS", "opencode=3m, Eigent=25m")
	t.Setenv("CIA_EDGE_HEALTH_PROBE_SHORTCUT", "false")
	cfg, err := ConfigFromEnv()
	if err != nil {
		t.Fatal(err)
	}
	if cfg.QueueWait != 45*time.Second || cfg.QueueWaitAgent != 20*time.Minute {
		t.Fatalf("waits = %v / %v", cfg.QueueWait, cfg.QueueWaitAgent)
	}
	if cfg.ClientQueueWait["opencode"] != 3*time.Minute || cfg.ClientQueueWait["eigent"] != 25*time.Minute {
		t.Fatalf("per-client waits = %v", cfg.ClientQueueWait)
	}
	if cfg.HealthProbeShortcut {
		t.Fatal("CIA_EDGE_HEALTH_PROBE_SHORTCUT=false was ignored")
	}

	for _, bad := range []string{"opencode", "opencode=soon", "opencode=-1s", "Bad Label=1s", "=1s"} {
		t.Setenv("CIA_EDGE_QUEUE_WAIT_CLIENTS", bad)
		if _, err := ConfigFromEnv(); err == nil {
			t.Errorf("CIA_EDGE_QUEUE_WAIT_CLIENTS=%q was accepted", bad)
		}
	}
}

func TestConfigRejectsANonPositiveAgentWait(t *testing.T) {
	cfg := testConfig("http://127.0.0.1:19292")
	cfg.QueueWaitAgent = 0
	if err := cfg.Validate(); err == nil {
		t.Fatal("a zero agent queue wait was accepted")
	}
}
