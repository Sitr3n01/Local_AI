package edge

import (
	"fmt"
	"strings"
)

// Per-model request shaping data, resolved from the manifest's top-level
// sampling_profiles, the model's reasoning_control and its optional
// effort_policy (docs/adr/0024). The edge reads it to fill in sampling the
// client did not send, to translate thinking and effort into what each chat
// template actually reads, and to publish the same defaults in the `cia`
// block of /v1/models.

// effortOrder lists the effort levels from least to most.
var effortOrder = []string{"low", "medium", "high", "xhigh", "max"}

func effortRank(level string) int {
	for index, candidate := range effortOrder {
		if candidate == level {
			return index
		}
	}
	return -1
}

// SamplingSet is one named group of sampling parameters. A nil field means the
// runtime's own default applies.
type SamplingSet struct {
	Temperature     *float64
	TopP            *float64
	TopK            *int
	MinP            *float64
	PresencePenalty *float64
	RepeatPenalty   *float64
}

// EffortLists are the three lists a mode carries: the level it starts at, the
// levels a user may pick freely and the levels offered only behind the app's
// experimental switch. The server never refuses a level; the app applies them.
type EffortLists struct {
	Default      string
	Selectable   []string
	Experimental []string
}

// ModeShaping is the sampling default of one mode (chat or agent).
type ModeShaping struct {
	Set                string
	SetWhenThinkingOff string
	Thinking           string // "on" or "off"
	Effort             EffortLists
	MaxTokens          int
}

// EffortValue is what one effort level becomes on the wire: a template value
// (Text, when effort travels through chat_template_kwargs or as a top-level
// field) or a reasoning token budget (Tokens, when it travels as
// reasoning_budget_tokens).
type EffortValue struct {
	Text   string
	Tokens int
}

// ReasoningControl says how thinking and effort reach the model.
type ReasoningControl struct {
	ThinkingVia string // chat_template_kwargs | none
	ThinkingKey string
	EffortVia   string // chat_template_kwargs | top_level | reasoning_budget | none
	EffortKey   string
	Levels      map[string]EffortValue
}

// Shaping is a model's resolved profile.
type Shaping struct {
	Profile     string
	WeightClass string
	Sets        map[string]SamplingSet
	Modes       map[string]ModeShaping
	Control     ReasoningControl
}

// levelNames returns the effort levels the model can express, least first.
func (c ReasoningControl) levelNames() []string {
	names := make([]string, 0, len(c.Levels))
	for _, level := range effortOrder {
		if _, ok := c.Levels[level]; ok {
			names = append(names, level)
		}
	}
	return names
}

// nearestLevel maps a requested effort onto one the model expresses: the
// requested level itself, else the closest lower one, else the lowest higher
// one. Levels are never invented, and a request is never made more expensive
// than it asked to be.
func (c ReasoningControl) nearestLevel(level string) (string, bool) {
	rank := effortRank(level)
	if rank < 0 || len(c.Levels) == 0 {
		return "", false
	}
	for probe := rank; probe >= 0; probe-- {
		if _, ok := c.Levels[effortOrder[probe]]; ok {
			return effortOrder[probe], true
		}
	}
	for probe := rank + 1; probe < len(effortOrder); probe++ {
		if _, ok := c.Levels[effortOrder[probe]]; ok {
			return effortOrder[probe], true
		}
	}
	return "", false
}

// Manifest-side shapes, decoded by gopkg.in/yaml.v3.

type manifestSamplingSet struct {
	Temperature     *float64 `yaml:"temperature"`
	TopP            *float64 `yaml:"top_p"`
	TopK            *int     `yaml:"top_k"`
	MinP            *float64 `yaml:"min_p"`
	PresencePenalty *float64 `yaml:"presence_penalty"`
	RepeatPenalty   *float64 `yaml:"repeat_penalty"`
}

type manifestEffortLists struct {
	Default      string   `yaml:"default"`
	Selectable   []string `yaml:"selectable"`
	Experimental []string `yaml:"experimental"`
}

type manifestSamplingMode struct {
	Set                string              `yaml:"set"`
	SetWhenThinkingOff string              `yaml:"set_when_thinking_off"`
	Thinking           string              `yaml:"thinking"`
	Effort             manifestEffortLists `yaml:"effort"`
	MaxTokens          *int                `yaml:"max_tokens"`
}

type manifestSamplingProfile struct {
	Sets  map[string]manifestSamplingSet  `yaml:"sets"`
	Modes map[string]manifestSamplingMode `yaml:"modes"`
}

type manifestModeOverride struct {
	Default      string   `yaml:"default"`
	Selectable   []string `yaml:"selectable"`
	Experimental []string `yaml:"experimental"`
	Thinking     string   `yaml:"thinking"`
}

type manifestReasoningControl struct {
	Thinking struct {
		Via string `yaml:"via"`
		Key string `yaml:"key"`
	} `yaml:"thinking"`
	Effort struct {
		Via    string         `yaml:"via"`
		Key    string         `yaml:"key"`
		Levels map[string]any `yaml:"levels"`
	} `yaml:"effort"`
}

func (s manifestSamplingSet) resolve() SamplingSet { return SamplingSet(s) }

// buildShaping resolves one model's profile. A model that names no sampling
// profile and no reasoning control gets none, and its requests are never
// shaped. A name that does not exist is a manifest error, not a silent no-op.
func buildShaping(entry manifestModel, profiles map[string]manifestSamplingProfile) (*Shaping, error) {
	name := strings.TrimSpace(entry.SamplingProfile)
	if name == "" && entry.ReasoningControl == nil {
		return nil, nil
	}
	shaping := &Shaping{
		Profile:     name,
		WeightClass: strings.ToLower(strings.TrimSpace(entry.WeightClass)),
		Sets:        map[string]SamplingSet{},
		Modes:       map[string]ModeShaping{},
	}
	if name != "" {
		profile, ok := profiles[name]
		if !ok {
			return nil, fmt.Errorf("model %q names sampling profile %q, which sampling_profiles does not define", entry.ID, name)
		}
		for setName, set := range profile.Sets {
			shaping.Sets[setName] = set.resolve()
		}
		for mode, declared := range profile.Modes {
			if mode != "chat" && mode != "agent" {
				continue
			}
			if declared.Set != "" {
				if _, ok := shaping.Sets[declared.Set]; !ok {
					return nil, fmt.Errorf("model %q mode %q names unknown sampling set %q", entry.ID, mode, declared.Set)
				}
			}
			resolved := ModeShaping{
				Set:                declared.Set,
				SetWhenThinkingOff: declared.SetWhenThinkingOff,
				Thinking:           declared.Thinking,
				Effort: EffortLists{
					Default:      declared.Effort.Default,
					Selectable:   append([]string(nil), declared.Effort.Selectable...),
					Experimental: append([]string(nil), declared.Effort.Experimental...),
				},
			}
			if declared.MaxTokens != nil {
				resolved.MaxTokens = *declared.MaxTokens
			}
			if override, ok := entry.EffortPolicy[mode]; ok {
				resolved.Effort = EffortLists{
					Default:      override.Default,
					Selectable:   append([]string(nil), override.Selectable...),
					Experimental: append([]string(nil), override.Experimental...),
				}
				if override.Thinking != "" {
					resolved.Thinking = override.Thinking
				}
			}
			shaping.Modes[mode] = resolved
		}
	}
	if control := entry.ReasoningControl; control != nil {
		shaping.Control.ThinkingVia = control.Thinking.Via
		shaping.Control.ThinkingKey = control.Thinking.Key
		shaping.Control.EffortVia = control.Effort.Via
		shaping.Control.EffortKey = control.Effort.Key
		shaping.Control.Levels = make(map[string]EffortValue, len(control.Effort.Levels))
		for level, raw := range control.Effort.Levels {
			if effortRank(level) < 0 {
				return nil, fmt.Errorf("model %q declares unknown effort level %q", entry.ID, level)
			}
			switch value := raw.(type) {
			case string:
				shaping.Control.Levels[level] = EffortValue{Text: value}
			case int:
				shaping.Control.Levels[level] = EffortValue{Tokens: value}
			default:
				return nil, fmt.Errorf("model %q effort level %q must be a string or a token budget", entry.ID, level)
			}
		}
	}
	return shaping, nil
}
