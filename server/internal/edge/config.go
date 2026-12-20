package edge

import (
	"errors"
	"fmt"
	"io"
	"net"
	"net/url"
	"os"
	"strconv"
	"strings"
	"time"
)

const (
	DefaultDataAddr        = "127.0.0.1:8090"
	DefaultControlAddr     = "127.0.0.1:8091"
	DefaultUpstreamURL     = "http://127.0.0.1:9292"
	DefaultModelID         = "local-coding"
	DefaultMaxWireBytes    = int64(16 << 20)
	DefaultMaxDecodedBytes = int64(64 << 20)
	DefaultMaxRatio        = int64(100)
	DefaultMaxActive       = 1
	// Claude Code/Cowork may issue several authenticated subrequests for one
	// user action. Keep them cancellable in the bounded queue instead of
	// immediately creating a retry storm after four pending requests.
	DefaultMaxQueue  = 16
	DefaultQueueWait = 120 * time.Second
	// DefaultQueueWaitAgent is how long a long-running agent client (Eigent)
	// may wait for its turn. Its turns reach roughly 530 s; with two agents and
	// an interactive request in front, 120 s guaranteed a 429 for the second
	// agent. Fifteen minutes covers one full turn ahead plus a second one.
	DefaultQueueWaitAgent = 900 * time.Second
	// Time allowed for the upstream's response *headers*. Streaming requests
	// see them immediately, so this binds only non-streaming ones - where
	// llama-server buffers the whole completion before replying and the wait is
	// therefore the entire generation.
	//
	// 1800s was sized for an 8192-token ceiling. The Huge profile raises that
	// ceiling to 32768, and decode was measured as low as 16.04 t/s on this
	// adapter once occupancy passes ~96%; 32768 tokens at that rate is 2043s,
	// and a long prefill is charged on top of it. The old value would have
	// turned a working generation into a timeout that looks like a hang.
	//
	// Derived, not guessed: 32768 tokens at a conservative 12 t/s floor is
	// 2731s, plus roughly 1100s to prefill a 221184-token compaction threshold
	// at the ~200 t/s measured for a filled window. Rounded to one hour.
	//
	// The edge has no per-model timeout today, so this is a single global knob
	// and raising it is a real trade: a genuinely hung upstream now takes an
	// hour to surface on a non-streaming request. Per-profile timeouts are the
	// correct fix and are recorded as a follow-up rather than improvised here.
	DefaultHeaderTimeout   = 3600 * time.Second
	DefaultShutdownTimeout = 15 * time.Second
)

// Model is the stable, public model identity exposed by the edge. It is kept
// intentionally small: provenance and runtime details belong to the generated
// model manifest, not to the OpenAI-compatible wire response.
type Model struct {
	ID      string `json:"id"`
	Object  string `json:"object"`
	OwnedBy string `json:"owned_by"`
	// DisplayName and Capabilities are additive metadata for gateway clients.
	// They deliberately do not replace the stable provider model ID.
	DisplayName  string       `json:"display_name,omitempty"`
	Capabilities Capabilities `json:"capabilities,omitempty"`
	State        string       `json:"-"`
	Deployments  []string     `json:"-"`

	// Admission-control inputs. All of them are optional in the manifest; a nil
	// value means "not measured", which is stricter than zero, not laxer.
	PeakCommitGiB *float64 `json:"-"`
	PeakVRAMGiB   *float64 `json:"-"`
	PeakRAMGiB    *float64 `json:"-"`
	DeviceVRAMGiB *float64 `json:"-"`
	// UsableVRAMGiB is the runtime device's measured ceiling of dedicated memory
	// the whole adapter reaches before the driver pages into shared memory
	// (runtimes[].device.usable_vram_mib). Nil turns the live VRAM check off for
	// this model, so admission keeps the static device budget alone.
	UsableVRAMGiB *float64 `json:"-"`
	// VariantVRAMGiB may further restrict cold alternatives on this runtime.
	VariantVRAMGiB *float64 `json:"-"`
	CacheRAMMiB    *int     `json:"-"`
	// OffloadsTensors marks a model that deliberately keeps part of its weights
	// in system RAM. Such a model cannot be admitted on an unmeasured profile.
	OffloadsTensors bool `json:"-"`
	// ArtifactPath and ArtifactBytes locate and size the weights file. They are
	// used only to say whether the file is still there; the path identifies the
	// machine, so it is never published.
	ArtifactPath  string `json:"-"`
	ArtifactBytes *int64 `json:"-"`

	// ContextTokens is the context window the profile loads, in tokens. It is
	// published as context_length on /v1/models so a client can size its
	// prompts to the model instead of guessing; it is omitted when the manifest
	// does not state one, never published as zero.
	ContextTokens *int `json:"context_length,omitempty"`

	// Observability only. These are reported through /api/v1/status so an
	// operator can see which build is actually serving, and are excluded from
	// /v1/models so the public model list carries nothing else new.
	Runtime     RuntimeSummary    `json:"-"`
	Profile     ProfileSummary    `json:"-"`
	Checkpoints CheckpointSummary `json:"-"`

	// Tiers are the context windows the model can be served at, ascending, each
	// loaded as its own router process. A model that declares fewer than two has
	// one implicit tier keyed by its own ID, so the router sees exactly what it
	// always did. See placements.go and docs/adr/0024.
	Tiers       []Tier `json:"-"`
	PreloadTier string `json:"-"`
	// Shaping is what request shaping needs: the sampling presets, the way
	// thinking and effort reach the template, and the informative weight class.
	// Nil means the manifest states none and a request is never shaped.
	Shaping *Shaping `json:"-"`
	// Tier, Variant and RouterKey are set only on a view of one tier (see
	// viewOf); they are empty on the configured model.
	Tier      string `json:"-"`
	Variant   string `json:"-"`
	RouterKey string `json:"-"`
}

// Capabilities are qualified model properties. A false value is never
// upgraded by a protocol adapter: a request that needs an absent feature must
// fail instead of silently selecting another local model.
type Capabilities struct {
	Responses        bool `json:"responses,omitempty" yaml:"responses"`
	ChatCompletions  bool `json:"chat_completions,omitempty" yaml:"chat_completions"`
	Streaming        bool `json:"streaming,omitempty" yaml:"streaming"`
	FunctionCalling  bool `json:"function_calling,omitempty" yaml:"function_calling"`
	StructuredOutput bool `json:"structured_output,omitempty" yaml:"structured_output"`
	Reasoning        bool `json:"reasoning,omitempty" yaml:"reasoning"`
	// Vision: the profile loads a vision projector and its image check passed
	// (ADR 0029). Omitted from /v1/models while false, like the others.
	Vision bool `json:"vision,omitempty" yaml:"vision"`
}

// MoEOffloadSummary is the typed MoE expert placement a profile declares.
// cpu_layers=0 is a meaningful full-GPU control cell, so real offload must be
// derived from the value rather than the presence of this object.
type MoEOffloadSummary struct {
	CPULayers *int  `json:"cpu_layers,omitempty"`
	CPUAll    *bool `json:"cpu_all,omitempty"`
}

func (m MoEOffloadSummary) Offloads() bool {
	if m.CPUAll != nil && *m.CPUAll {
		return true
	}
	return m.CPULayers != nil && *m.CPULayers > 0
}

func (m MoEOffloadSummary) Configured() bool {
	return m.CPULayers != nil || m.CPUAll != nil
}

// ProfileSummary is what an operator needs to see to know which of the three
// Qwen3.8 classes is actually serving. Context alone does not distinguish them:
// Deep and Agent differ by weights and cache precision, Agent and Huge by
// output and reasoning budget. Reported through /api/v1/status only, never
// consulted on the request path, and excluded from /v1/models so the public
// model list is byte-identical to what it was.
type ProfileSummary struct {
	UBatchSize       *int               `json:"ubatch_size,omitempty"`
	MMProjOffload    *bool              `json:"mmproj_offload,omitempty"`
	DraftNMax        *int               `json:"draft_n_max,omitempty"`
	DraftNUBatch     *int               `json:"draft_n_ubatch,omitempty"`
	Threads          *int               `json:"threads,omitempty"`
	CacheRAMMiB      *int               `json:"cache_ram_mib,omitempty"`
	Weights          string             `json:"weights,omitempty"`
	CacheTypeK       string             `json:"cache_type_k,omitempty"`
	CacheTypeV       string             `json:"cache_type_v,omitempty"`
	MaxOutputTokens  *int               `json:"max_output_tokens,omitempty"`
	ImageTokens      *int               `json:"image_tokens,omitempty"`
	NPredict         *int               `json:"n_predict,omitempty"`
	ReasoningBudget  *int               `json:"reasoning_budget,omitempty"`
	CompactThreshold *int               `json:"compact_threshold_tokens,omitempty"`
	MoEOffload       *MoEOffloadSummary `json:"moe_offload,omitempty"`
}

// RuntimeSummary identifies a runtime by what it is rather than by where it was
// installed. Two builds of the same engine differ here by variant, commit, and
// artifact hash; a directory name distinguishes nothing.
type RuntimeSummary struct {
	ID                     string `json:"id"`
	State                  string `json:"state,omitempty"`
	Engine                 string `json:"engine,omitempty"`
	Variant                string `json:"variant,omitempty"`
	Backend                string `json:"backend,omitempty"`
	SourceRepository       string `json:"source_repository,omitempty"`
	Commit                 string `json:"commit,omitempty"`
	ArtifactSHA256Prefix   string `json:"artifact_sha256_prefix,omitempty"`
	CheckpointCapable      bool   `json:"checkpoint_capable"`
	CheckpointFixReference string `json:"checkpoint_fix_reference,omitempty"`
}

// CheckpointSummary is the checkpoint configuration a model asks the runtime
// for. Nil means the field is absent from the manifest and the runtime's own
// default applies, which is not the same as zero.
type CheckpointSummary struct {
	Count   *int `json:"ctx_checkpoints"`
	MinStep *int `json:"checkpoint_min_step"`
}

// Configured reports whether the manifest states a checkpoint policy at all.
// A configuration on a runtime that cannot restore hybrid checkpoints is inert,
// which is why the status reports both this and the runtime's capability.
func (c CheckpointSummary) Configured() bool {
	return c.Count != nil || c.MinStep != nil
}

// Config contains every network and admission-control decision made by the
// edge. Addresses and the upstream are validated as loopback-only by Validate.
type Config struct {
	DataAddr       string
	ControlAddr    string
	UpstreamURL    string
	InferenceToken string
	AdminToken     string
	RouterToken    string
	// ClaudeGatewayToken is deliberately distinct from every CIA control-plane
	// credential. It is accepted only by the Anthropic-compatible gateway
	// surface and remains optional until Claude Desktop 3P is explicitly
	// provisioned.
	ClaudeGatewayToken string
	Models             []Model
	// PublicModelID is provider.public_model. Readiness and the headline
	// capacity figure are reported for this model specifically; the position of
	// an entry in Models must never carry meaning.
	PublicModelID string
	Version       string
	// Release is the installed release identity, when the deployment
	// transaction wrote one. Nil means "not deployed through the transaction",
	// which stays serviceable: release metadata is observability, not a gate.
	Release *ReleaseInfo
	// Environment is the deployment this process serves. It is used to bind the
	// release manifest and the administrative pipe name to one deployment.
	Environment string
	// AdminPipe is the DACL-protected named-pipe path for administrative
	// mutations. Empty disables the transport and leaves only the deprecated
	// HTTP control plane.
	AdminPipe string

	MaxWireBytes    int64
	MaxDecodedBytes int64
	MaxRatio        int64
	MaxActive       int
	MaxQueue        int
	// QueueWait is the longest an interactive client waits for its turn.
	// QueueWaitAgent is the same limit for long-running agent clients (see
	// agentClientLabels). ClientQueueWait overrides either per client label.
	QueueWait       time.Duration
	QueueWaitAgent  time.Duration
	ClientQueueWait map[string]time.Duration
	// HealthProbeShortcut answers Claude Desktop's one-token start-up probe
	// without inference while the gate is busy. See ADR 0026.
	HealthProbeShortcut bool
	// ContextAuto turns on adaptive context tiers. Off (CIA_EDGE_CONTEXT_AUTO=off)
	// always loads the largest non-experimental tier, which is what every model
	// did before tiers existed.
	ContextAuto bool
	// VRAMAdmission refuses a model load that does not fit the VRAM the adapter
	// has free right now, measured live, instead of loading it to page into
	// shared memory. It only acts on a model whose runtime declares
	// usable_vram_mib. Off (CIA_EDGE_VRAM_ADMISSION=off) keeps the static budget
	// alone, as before.
	VRAMAdmission bool
	// SamplingPolicy maps a client label to the apply mode its requests get when
	// they do not state one (CIA_EDGE_SAMPLING_POLICY=eigent:override).
	SamplingPolicy  map[string]string
	HeaderTimeout   time.Duration
	ShutdownTimeout time.Duration
	LogOutput       io.Writer
}

func DefaultConfig() Config {
	return Config{
		DataAddr:    DefaultDataAddr,
		ControlAddr: DefaultControlAddr,
		UpstreamURL: DefaultUpstreamURL,
		Models: []Model{{
			ID:          DefaultModelID,
			Object:      "model",
			OwnedBy:     "local",
			State:       "candidate",
			Deployments: []string{"canary"},
			Capabilities: Capabilities{
				ChatCompletions: true,
				Streaming:       true,
				FunctionCalling: true,
			},
		}},
		PublicModelID:   DefaultModelID,
		Version:         "dev",
		MaxWireBytes:    DefaultMaxWireBytes,
		MaxDecodedBytes: DefaultMaxDecodedBytes,
		MaxRatio:        DefaultMaxRatio,
		MaxActive:       DefaultMaxActive,
		MaxQueue:        DefaultMaxQueue,
		QueueWait:       DefaultQueueWait,
		QueueWaitAgent:  DefaultQueueWaitAgent,
		HeaderTimeout:   DefaultHeaderTimeout,
		ShutdownTimeout: DefaultShutdownTimeout,
		LogOutput:       os.Stdout,

		HealthProbeShortcut: true,
		ContextAuto:         true,
		VRAMAdmission:       true,
	}
}

// ConfigFromEnv reads process-local configuration. Secrets are deliberately
// accepted only through environment variables and never through command-line
// arguments, which keeps them out of process listings and generated configs.
func ConfigFromEnv() (Config, error) {
	cfg := DefaultConfig()
	cfg.DataAddr = envOr("CIA_EDGE_DATA_ADDR", cfg.DataAddr)
	cfg.ControlAddr = envOr("CIA_EDGE_CONTROL_ADDR", cfg.ControlAddr)
	cfg.UpstreamURL = envOr("CIA_EDGE_UPSTREAM_URL", cfg.UpstreamURL)
	cfg.InferenceToken = os.Getenv("CIA_INFERENCE_TOKEN")
	cfg.AdminToken = os.Getenv("CIA_ADMIN_TOKEN")
	cfg.RouterToken = os.Getenv("CIA_ROUTER_TOKEN")
	cfg.ClaudeGatewayToken = os.Getenv("CIA_CLAUDE_GATEWAY_TOKEN")
	cfg.Version = envOr("CIA_EDGE_VERSION", cfg.Version)

	var err error
	if cfg.MaxActive, err = envInt("CIA_EDGE_MAX_ACTIVE", cfg.MaxActive); err != nil {
		return Config{}, err
	}
	if cfg.MaxQueue, err = envInt("CIA_EDGE_MAX_QUEUE", cfg.MaxQueue); err != nil {
		return Config{}, err
	}
	if cfg.QueueWait, err = envDuration("CIA_EDGE_QUEUE_WAIT", cfg.QueueWait); err != nil {
		return Config{}, err
	}
	if cfg.QueueWaitAgent, err = envDuration("CIA_EDGE_QUEUE_WAIT_AGENT", cfg.QueueWaitAgent); err != nil {
		return Config{}, err
	}
	if cfg.ClientQueueWait, err = envClientWaits("CIA_EDGE_QUEUE_WAIT_CLIENTS"); err != nil {
		return Config{}, err
	}
	if cfg.HealthProbeShortcut, err = envBool("CIA_EDGE_HEALTH_PROBE_SHORTCUT", cfg.HealthProbeShortcut); err != nil {
		return Config{}, err
	}
	if cfg.ContextAuto, err = envSwitch("CIA_EDGE_CONTEXT_AUTO", cfg.ContextAuto); err != nil {
		return Config{}, err
	}
	if cfg.VRAMAdmission, err = envSwitch("CIA_EDGE_VRAM_ADMISSION", cfg.VRAMAdmission); err != nil {
		return Config{}, err
	}
	if cfg.SamplingPolicy, err = envSamplingPolicy("CIA_EDGE_SAMPLING_POLICY"); err != nil {
		return Config{}, err
	}
	if cfg.HeaderTimeout, err = envDuration("CIA_EDGE_HEADER_TIMEOUT", cfg.HeaderTimeout); err != nil {
		return Config{}, err
	}
	if cfg.ShutdownTimeout, err = envDuration("CIA_EDGE_SHUTDOWN_TIMEOUT", cfg.ShutdownTimeout); err != nil {
		return Config{}, err
	}

	if err := cfg.Validate(); err != nil {
		return Config{}, err
	}
	return cfg, nil
}

func (c Config) Validate() error {
	if err := validateLoopbackAddr("data address", c.DataAddr); err != nil {
		return err
	}
	if err := validateLoopbackAddr("control address", c.ControlAddr); err != nil {
		return err
	}
	if c.DataAddr == c.ControlAddr {
		return errors.New("data and control addresses must be different")
	}

	u, err := url.Parse(c.UpstreamURL)
	if err != nil {
		return fmt.Errorf("invalid upstream URL: %w", err)
	}
	if u.Scheme != "http" || u.User != nil || u.RawQuery != "" || u.Fragment != "" {
		return errors.New("upstream URL must be a plain loopback http URL without credentials, query, or fragment")
	}
	if u.Path != "" && u.Path != "/" {
		return errors.New("upstream URL must not contain a path")
	}
	if err := validateLoopbackHost("upstream", u.Hostname()); err != nil {
		return err
	}
	if u.Port() == "" {
		return errors.New("upstream URL must include an explicit port")
	}
	if err := validatePort("upstream", u.Port()); err != nil {
		return err
	}

	if err := validateTokenSecret("CIA_INFERENCE_TOKEN", c.InferenceToken, false); err != nil {
		return err
	}
	if err := validateTokenSecret("CIA_ADMIN_TOKEN", c.AdminToken, false); err != nil {
		return err
	}
	if err := validateTokenSecret("CIA_ROUTER_TOKEN", c.RouterToken, true); err != nil {
		return err
	}
	if c.InferenceToken == c.AdminToken {
		return errors.New("inference and admin tokens must be different")
	}
	if c.RouterToken != "" && (c.RouterToken == c.InferenceToken || c.RouterToken == c.AdminToken) {
		return errors.New("router token must be different from inference and admin tokens")
	}
	if c.ClaudeGatewayToken != "" {
		if err := validateTokenSecret("CIA_CLAUDE_GATEWAY_TOKEN", c.ClaudeGatewayToken, false); err != nil {
			return err
		}
		if c.ClaudeGatewayToken == c.InferenceToken || c.ClaudeGatewayToken == c.AdminToken || c.ClaudeGatewayToken == c.RouterToken {
			return errors.New("claude gateway token must be distinct from inference, admin, and router tokens")
		}
	}
	if c.Environment != "" && c.Environment != "canary" && c.Environment != "final" {
		return errors.New("environment must be canary or final")
	}
	if len(c.Models) == 0 {
		return errors.New("at least one allowed model is required")
	}
	if strings.TrimSpace(c.PublicModelID) == "" {
		return errors.New("a public model ID is required")
	}
	seen := make(map[string]struct{}, len(c.Models))
	for _, model := range c.Models {
		if strings.TrimSpace(model.ID) == "" {
			return errors.New("model IDs cannot be empty")
		}
		if _, duplicate := seen[model.ID]; duplicate {
			return fmt.Errorf("duplicate model ID %q", model.ID)
		}
		if model.PeakCommitGiB != nil && *model.PeakCommitGiB <= 0 {
			return fmt.Errorf("model %q peak commit must be positive when configured", model.ID)
		}
		if model.PeakVRAMGiB != nil && *model.PeakVRAMGiB <= 0 {
			return fmt.Errorf("model %q peak VRAM must be positive when configured", model.ID)
		}
		if model.PeakRAMGiB != nil && *model.PeakRAMGiB <= 0 {
			return fmt.Errorf("model %q peak RAM must be positive when configured", model.ID)
		}
		if model.DeviceVRAMGiB != nil && *model.DeviceVRAMGiB <= 0 {
			return fmt.Errorf("model %q device VRAM budget must be positive when configured", model.ID)
		}
		if cap := model.VariantVRAMGiB; cap != nil && (*cap <= 0 || model.UsableVRAMGiB == nil || *cap > *model.UsableVRAMGiB) {
			return fmt.Errorf("model %q variant VRAM limit must be positive and within the usable budget", model.ID)
		}
		if model.CacheRAMMiB != nil && *model.CacheRAMMiB < 0 {
			return fmt.Errorf("model %q prompt cache size cannot be negative", model.ID)
		}
		seen[model.ID] = struct{}{}
	}
	if _, ok := seen[c.PublicModelID]; !ok {
		return fmt.Errorf("public model %q is not in the allowlist", c.PublicModelID)
	}
	if c.MaxWireBytes <= 0 || c.MaxDecodedBytes <= 0 || c.MaxDecodedBytes < c.MaxWireBytes {
		return errors.New("body limits must be positive and decoded limit must be at least the wire limit")
	}
	if c.MaxRatio <= 0 {
		return errors.New("maximum compression ratio must be positive")
	}
	if c.MaxActive <= 0 || c.MaxQueue < 0 || c.QueueWait <= 0 || c.QueueWaitAgent <= 0 {
		return errors.New("invalid admission-control configuration")
	}
	for label, wait := range c.ClientQueueWait {
		if _, ok := explicitClientLabel(label); !ok || wait <= 0 {
			return fmt.Errorf("client queue wait %q must name a client label and a positive duration", label)
		}
	}
	if c.MaxActive != 1 {
		return errors.New("single-model lifecycle and memory admission require exactly one active inference")
	}
	if c.HeaderTimeout <= 0 || c.ShutdownTimeout <= 0 {
		return errors.New("timeouts must be positive")
	}
	for label, apply := range c.SamplingPolicy {
		if _, ok := explicitClientLabel(label); !ok || !validApplyMode(apply) {
			return fmt.Errorf("sampling policy %q must name a client label and fill, override or none", label)
		}
	}
	return nil
}

func validateTokenSecret(name, token string, optional bool) error {
	if token == "" && optional {
		return nil
	}
	if len(token) < 32 || len(token) > 4096 || strings.ContainsAny(token, "\r\n") {
		return fmt.Errorf("%s must contain 32 to 4096 characters without line breaks", name)
	}
	return nil
}

func envOr(name, fallback string) string {
	if value := strings.TrimSpace(os.Getenv(name)); value != "" {
		return value
	}
	return fallback
}

func envInt(name string, fallback int) (int, error) {
	raw := strings.TrimSpace(os.Getenv(name))
	if raw == "" {
		return fallback, nil
	}
	value, err := strconv.Atoi(raw)
	if err != nil {
		return 0, fmt.Errorf("%s must be an integer: %w", name, err)
	}
	return value, nil
}

func envBool(name string, fallback bool) (bool, error) {
	raw := strings.TrimSpace(os.Getenv(name))
	if raw == "" {
		return fallback, nil
	}
	value, err := strconv.ParseBool(raw)
	if err != nil {
		return false, fmt.Errorf("%s must be a boolean: %w", name, err)
	}
	return value, nil
}

// envSwitch reads an on/off switch. It accepts what envBool does and also
// on and off, which is how an operator writes CIA_EDGE_CONTEXT_AUTO=off.
func envSwitch(name string, fallback bool) (bool, error) {
	raw := strings.ToLower(strings.TrimSpace(os.Getenv(name)))
	switch raw {
	case "":
		return fallback, nil
	case "on", "yes":
		return true, nil
	case "off", "no":
		return false, nil
	}
	value, err := strconv.ParseBool(raw)
	if err != nil {
		return false, fmt.Errorf("%s must be on or off: %w", name, err)
	}
	return value, nil
}

// envSamplingPolicy reads "label:apply,label:apply" (for example
// "eigent:override"). Unset means no per-client policy.
func envSamplingPolicy(name string) (map[string]string, error) {
	raw := strings.TrimSpace(os.Getenv(name))
	if raw == "" {
		return nil, nil
	}
	policy := make(map[string]string)
	for _, part := range strings.Split(raw, ",") {
		part = strings.TrimSpace(part)
		separator := strings.IndexAny(part, ":=")
		if separator < 0 {
			return nil, fmt.Errorf("%s entries must look like label:apply, got %q", name, part)
		}
		label := strings.ToLower(strings.TrimSpace(part[:separator]))
		apply := strings.ToLower(strings.TrimSpace(part[separator+1:]))
		if _, ok := explicitClientLabel(label); !ok || !validApplyMode(apply) {
			return nil, fmt.Errorf("%s entry %q must name a client label and fill, override or none", name, part)
		}
		policy[label] = apply
	}
	return policy, nil
}

// envClientWaits reads "label=duration,label=duration" (for example
// "eigent=20m,opencode=3m"). Unset means no per-client override.
func envClientWaits(name string) (map[string]time.Duration, error) {
	raw := strings.TrimSpace(os.Getenv(name))
	if raw == "" {
		return nil, nil
	}
	waits := make(map[string]time.Duration)
	for _, part := range strings.Split(raw, ",") {
		label, value, found := strings.Cut(strings.TrimSpace(part), "=")
		label = strings.ToLower(strings.TrimSpace(label))
		if _, ok := explicitClientLabel(label); !ok || !found {
			return nil, fmt.Errorf("%s entries must look like label=duration, got %q", name, part)
		}
		wait, err := time.ParseDuration(strings.TrimSpace(value))
		if err != nil || wait <= 0 {
			return nil, fmt.Errorf("%s: %q is not a positive duration", name, value)
		}
		waits[label] = wait
	}
	return waits, nil
}

func envDuration(name string, fallback time.Duration) (time.Duration, error) {
	raw := strings.TrimSpace(os.Getenv(name))
	if raw == "" {
		return fallback, nil
	}
	value, err := time.ParseDuration(raw)
	if err != nil {
		return 0, fmt.Errorf("%s must be a duration: %w", name, err)
	}
	return value, nil
}

func validateLoopbackAddr(label, addr string) error {
	host, port, err := net.SplitHostPort(addr)
	if err != nil {
		return fmt.Errorf("invalid %s %q: %w", label, addr, err)
	}
	if port == "" {
		return fmt.Errorf("%s must include a port", label)
	}
	if err := validatePort(label, port); err != nil {
		return err
	}
	if err := validateLoopbackHost(label, host); err != nil {
		return err
	}
	return nil
}

func validatePort(label, raw string) error {
	port, err := strconv.Atoi(raw)
	if err != nil || port < 1 || port > 65535 {
		return fmt.Errorf("%s must use a numeric port between 1 and 65535", label)
	}
	return nil
}

func validateLoopbackHost(label, host string) error {
	ip := net.ParseIP(strings.TrimSpace(host))
	if ip == nil || !ip.IsLoopback() {
		return fmt.Errorf("%s must use a literal loopback address", label)
	}
	return nil
}
