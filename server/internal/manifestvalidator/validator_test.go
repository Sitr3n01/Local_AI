package manifestvalidator

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
)

func TestRepositoryManifestMatchesSchema(t *testing.T) {
	schema, manifest := repositoryFiles(t)
	if err := Validate(schema, manifest); err != nil {
		t.Fatal(err)
	}
}

func TestSchemaRejectsMissingLicenseWrongTypeAndUnknownProperty(t *testing.T) {
	schema, manifest := repositoryFiles(t)
	var valid map[string]any
	if err := json.Unmarshal(manifest, &valid); err != nil {
		t.Fatal(err)
	}

	tests := map[string]func(map[string]any){
		"missing license": func(candidate map[string]any) {
			model := candidate["models"].([]any)[0].(map[string]any)
			delete(model["source"].(map[string]any), "license")
		},
		"wrong context type": func(candidate map[string]any) {
			candidate["models"].([]any)[0].(map[string]any)["context_tokens"] = "131072"
		},
		"unknown top-level property": func(candidate map[string]any) {
			candidate["unexpected"] = true
		},
	}
	for name, mutate := range tests {
		t.Run(name, func(t *testing.T) {
			copyData, err := json.Marshal(valid)
			if err != nil {
				t.Fatal(err)
			}
			var candidate map[string]any
			if err := json.Unmarshal(copyData, &candidate); err != nil {
				t.Fatal(err)
			}
			mutate(candidate)
			encoded, err := json.Marshal(candidate)
			if err != nil {
				t.Fatal(err)
			}
			if err := Validate(schema, encoded); err == nil {
				t.Fatal("invalid manifest passed schema validation")
			}
		})
	}
}

func repositoryFiles(t *testing.T) ([]byte, []byte) {
	t.Helper()
	root := filepath.Join("..", "..", "config")
	schema, err := os.ReadFile(filepath.Join(root, "models.schema.json"))
	if err != nil {
		t.Fatal(err)
	}
	manifest, err := os.ReadFile(filepath.Join(root, "models.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	return schema, manifest
}

// Context tiers, sampling profiles and reasoning control are closed objects: a
// misspelt field or an out-of-range value must fail schema validation instead of
// being ignored until a request depends on it (docs/adr/0024).
func TestSchemaRejectsMalformedTiersAndSamplingProfiles(t *testing.T) {
	schema, manifest := repositoryFiles(t)

	tiered := func(candidate map[string]any, id string) map[string]any {
		for _, entry := range candidate["models"].([]any) {
			model := entry.(map[string]any)
			if model["id"] == id {
				return model
			}
		}
		t.Fatalf("model %q is not in the repository manifest", id)
		return nil
	}
	const tieredID = "gemma4-12b-qat-ud-q4xl-256k"
	placement := func(candidate map[string]any, index int) map[string]any {
		return tiered(candidate, tieredID)["placements"].([]any)[index].(map[string]any)
	}
	profile := func(candidate map[string]any) map[string]any {
		return candidate["sampling_profiles"].(map[string]any)["gemma4"].(map[string]any)
	}

	tests := map[string]func(map[string]any){
		"single placement": func(c map[string]any) {
			model := tiered(c, tieredID)
			model["placements"] = model["placements"].([]any)[:1]
		},
		"tier name in capitals":        func(c map[string]any) { placement(c, 0)["name"] = "32K" },
		"unknown placement field":      func(c map[string]any) { placement(c, 0)["cpu_threads"] = 4 },
		"provenance missing":           func(c map[string]any) { delete(placement(c, 0)["resources"].(map[string]any), "provenance") },
		"provenance not a known value": func(c map[string]any) { placement(c, 0)["resources"].(map[string]any)["provenance"] = "guessed" },
		"rope scaling other than yarn": func(c map[string]any) { placement(c, 2)["rope_scaling"] = "linear" },
		"ubatch in the dead band":      func(c map[string]any) { placement(c, 0)["ubatch_size"] = 128 },
		"weight class unknown":         func(c map[string]any) { tiered(c, tieredID)["weight_class"] = "medium" },
		"temperature above 2": func(c map[string]any) {
			profile(c)["sets"].(map[string]any)["default"].(map[string]any)["temperature"] = 3
		},
		"top_p of zero": func(c map[string]any) {
			profile(c)["sets"].(map[string]any)["default"].(map[string]any)["top_p"] = 0
		},
		"unknown sampling field": func(c map[string]any) {
			profile(c)["sets"].(map[string]any)["default"].(map[string]any)["typical_p"] = 0.9
		},
		"effort level outside the vocabulary": func(c map[string]any) {
			profile(c)["modes"].(map[string]any)["chat"].(map[string]any)["effort"].(map[string]any)["default"] = "turbo"
		},
		"mode that is neither chat nor agent": func(c map[string]any) {
			modes := profile(c)["modes"].(map[string]any)
			modes["batch"] = modes["chat"]
		},
		"unknown effort mechanism": func(c map[string]any) {
			tiered(c, tieredID)["reasoning_control"].(map[string]any)["effort"].(map[string]any)["via"] = "magic"
		},
		"kwargs effort without a key": func(c map[string]any) {
			tiered(c, tieredID)["reasoning_control"].(map[string]any)["effort"].(map[string]any)["via"] = "chat_template_kwargs"
		},
		"budget effort naming a key": func(c map[string]any) {
			tiered(c, tieredID)["reasoning_control"].(map[string]any)["effort"].(map[string]any)["key"] = "reasoning_effort"
		},
		"thinking none naming a key": func(c map[string]any) {
			tiered(c, tieredID)["reasoning_control"].(map[string]any)["thinking"] = map[string]any{"via": "none", "key": "enable_thinking"}
		},
	}
	for name, mutate := range tests {
		t.Run(name, func(t *testing.T) {
			var candidate map[string]any
			if err := json.Unmarshal(manifest, &candidate); err != nil {
				t.Fatal(err)
			}
			mutate(candidate)
			encoded, err := json.Marshal(candidate)
			if err != nil {
				t.Fatal(err)
			}
			if err := Validate(schema, encoded); err == nil {
				t.Fatal("malformed tier or sampling profile passed schema validation")
			}
		})
	}
}
