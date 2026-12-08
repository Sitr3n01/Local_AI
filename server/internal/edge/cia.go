package edge

// The `cia` block of an OpenAI-catalog model in GET /v1/models: what a client
// needs to size its prompts to the context tiers a model really has and to
// start from the same sampling, thinking and effort defaults the edge itself
// fills in. The shape is the contract's (CONTRATO-PERFIS.md in IA_SH_2);
// everything in it is derived from the manifest, none of it measured at run
// time. A catalog without the block is how an older server looks, and a client
// then treats the model as one fixed window with no defaults.

const ciaVersion = 1

type ciaBlock struct {
	V           int          `json:"v"`
	WeightClass string       `json:"weight_class,omitempty"`
	Context     ciaContext   `json:"context"`
	Reasoning   ciaReasoning `json:"reasoning"`
	Modes       ciaModes     `json:"modes"`
}

type ciaContext struct {
	Default     string    `json:"default"`
	AutoCeiling string    `json:"auto_ceiling"`
	Tiers       []ciaTier `json:"tiers"`
}

type ciaTier struct {
	Name                   string `json:"name"`
	Tokens                 int    `json:"tokens"`
	MaxOutputTokens        int    `json:"max_output_tokens"`
	CompactThresholdTokens int    `json:"compact_threshold_tokens"`
	Experimental           bool   `json:"experimental"`
	Admissible             bool   `json:"admissible"`
}

type ciaReasoning struct {
	Qualified      bool     `json:"qualified"`
	ThinkingToggle bool     `json:"thinking_toggle"`
	EffortLevels   []string `json:"effort_levels"`
}

// ciaModes carries the modes a model is described for. A mode the manifest
// states no profile for is left out.
type ciaModes struct {
	Chat  *ciaMode `json:"chat,omitempty"`
	Agent *ciaMode `json:"agent,omitempty"`
}

type ciaMode struct {
	Thinking                string       `json:"thinking"`
	Effort                  ciaEffort    `json:"effort"`
	Set                     string       `json:"set,omitempty"`
	Sampling                ciaSampling  `json:"sampling"`
	SetWhenThinkingOff      string       `json:"set_when_thinking_off,omitempty"`
	SamplingWhenThinkingOff *ciaSampling `json:"sampling_when_thinking_off,omitempty"`
	MaxTokens               int          `json:"max_tokens,omitempty"`
}

type ciaEffort struct {
	Default      string   `json:"default"`
	Selectable   []string `json:"selectable"`
	Experimental []string `json:"experimental"`
}

// ciaSampling lists the fields a set states, in the contract's order. A field
// a set does not state is absent, which means the runtime's own default.
type ciaSampling struct {
	Temperature     *float64 `json:"temperature,omitempty"`
	TopP            *float64 `json:"top_p,omitempty"`
	TopK            *int     `json:"top_k,omitempty"`
	MinP            *float64 `json:"min_p,omitempty"`
	PresencePenalty *float64 `json:"presence_penalty,omitempty"`
	RepeatPenalty   *float64 `json:"repeat_penalty,omitempty"`
}

// ciaSamplingOf publishes a set as it is: the two types carry the same fields
// in the same order, and a conversion keeps it that way.
func ciaSamplingOf(set SamplingSet) ciaSampling { return ciaSampling(set) }

func nonNil(values []string) []string {
	if values == nil {
		return []string{}
	}
	return values
}

// buildCIA derives the block for one model. It returns nil for a model that
// states neither a window nor a profile, because there would be nothing in it.
func buildCIA(model Model) *ciaBlock {
	tiers := model.tierList()
	hasWindow := false
	for _, tier := range tiers {
		if tier.Tokens > 0 {
			hasWindow = true
		}
	}
	if !hasWindow && model.Shaping == nil {
		return nil
	}
	ceiling := model.ceilingTier()
	block := &ciaBlock{
		V:       ciaVersion,
		Context: ciaContext{Default: contextAuto, AutoCeiling: ceiling.Name, Tiers: make([]ciaTier, 0, len(tiers))},
		Reasoning: ciaReasoning{
			Qualified:    model.Capabilities.Reasoning,
			EffortLevels: []string{},
		},
		Modes: ciaModes{},
	}
	if model.Shaping != nil {
		block.WeightClass = model.Shaping.WeightClass
	}
	for _, tier := range tiers {
		if tier.Tokens <= 0 {
			continue
		}
		admissible := staticallyAdmissible(model.viewOf(tier))
		if tier.Experimental {
			// An experimental window is offered as usable only once it has been
			// measured; an estimate is not evidence that it fits.
			admissible = admissible && tier.Measured
		}
		block.Context.Tiers = append(block.Context.Tiers, ciaTier{
			Name:                   tier.Name,
			Tokens:                 tier.Tokens,
			MaxOutputTokens:        tier.MaxOutputTokens,
			CompactThresholdTokens: tier.CompactThreshold,
			Experimental:           tier.Experimental,
			Admissible:             admissible,
		})
	}
	shaping := model.Shaping
	if shaping == nil {
		return block
	}
	if model.Capabilities.Reasoning {
		block.Reasoning.ThinkingToggle = shaping.Control.ThinkingVia != "" && shaping.Control.ThinkingVia != "none"
		if shaping.Control.EffortVia != "" && shaping.Control.EffortVia != "none" {
			block.Reasoning.EffortLevels = shaping.Control.levelNames()
		}
	}
	for _, name := range []string{modeChat, modeAgent} {
		declared, ok := shaping.Modes[name]
		if !ok {
			continue
		}
		mode := &ciaMode{
			Thinking: declared.Thinking,
			Effort: ciaEffort{
				Default:      declared.Effort.Default,
				Selectable:   nonNil(declared.Effort.Selectable),
				Experimental: nonNil(declared.Effort.Experimental),
			},
			Set:       declared.Set,
			MaxTokens: declared.MaxTokens,
		}
		if !model.Capabilities.Reasoning {
			// A model not qualified to reason can only be told not to.
			mode.Thinking = "off"
		}
		if set, found := shaping.Sets[declared.Set]; found {
			mode.Sampling = ciaSamplingOf(set)
		}
		if declared.SetWhenThinkingOff != "" {
			mode.SetWhenThinkingOff = declared.SetWhenThinkingOff
			if set, found := shaping.Sets[declared.SetWhenThinkingOff]; found {
				sampling := ciaSamplingOf(set)
				mode.SamplingWhenThinkingOff = &sampling
			}
		}
		if name == modeChat {
			block.Modes.Chat = mode
		} else {
			block.Modes.Agent = mode
		}
	}
	return block
}

// openAICatalogModel is a model as GET /v1/models lists it to an OpenAI-style
// client: the stable identity, context_length as the ceiling automatic
// selection will grow to, and the cia block. The embedded Model's own
// context_length (the model-level window) is shadowed by the field here.
type openAICatalogModel struct {
	Model
	ContextLength *int      `json:"context_length,omitempty"`
	CIA           *ciaBlock `json:"cia,omitempty"`
}

// autoCeilingTokens is the window a client should size prompts to: the largest
// non-experimental tier admission accepts. Nil for a model that states none.
func (m Model) autoCeilingTokens() *int {
	ceiling := m.ceilingTier()
	if ceiling.Tokens <= 0 {
		return nil
	}
	tokens := ceiling.Tokens
	return &tokens
}

func openAICatalogModels(models []Model) []openAICatalogModel {
	catalog := make([]openAICatalogModel, 0, len(models))
	for _, model := range models {
		catalog = append(catalog, openAICatalogModel{
			Model:         model,
			ContextLength: model.autoCeilingTokens(),
			CIA:           buildCIA(model),
		})
	}
	return catalog
}
