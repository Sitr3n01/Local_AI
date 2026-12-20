package edge

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"testing"

	"gopkg.in/yaml.v3"
)

type routerKeyFixture struct {
	Version int `json:"version"`
	Valid   []struct {
		ID      string `json:"id"`
		Tier    string `json:"tier"`
		Variant string `json:"variant"`
		Key     string `json:"key"`
	} `json:"valid"`
	Invalid []struct {
		ID      string `json:"id"`
		Tier    string `json:"tier"`
		Variant string `json:"variant"`
		Why     string `json:"why"`
	} `json:"invalid"`
}

func loadRouterKeyFixture(t *testing.T) routerKeyFixture {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("..", "..", "testdata", "router-keys.json"))
	if err != nil {
		t.Fatal(err)
	}
	var fixture routerKeyFixture
	if err := json.Unmarshal(data, &fixture); err != nil {
		t.Fatal(err)
	}
	if fixture.Version != 1 || len(fixture.Valid) == 0 || len(fixture.Invalid) == 0 {
		t.Fatalf("router key fixture is empty or has an unknown version: %+v", fixture)
	}
	return fixture
}

// The fixture is shared with scripts/v2/Test-V2Manifest.ps1, which asserts the
// same rows against Get-V2PlacementRouterKey. A row that one implementation
// accepts and the other refuses is a router key the generator would emit and the
// edge would never find.
func TestPlacementRouterKeyMatchesSharedFixture(t *testing.T) {
	fixture := loadRouterKeyFixture(t)
	resolve := func(id, name, variant string) (string, error) {
		base, err := PlacementRouterKey(id, name)
		if err != nil || variant == "" {
			return base, err
		}
		return variantRouterKey(base, variant)
	}
	for _, row := range fixture.Valid {
		got, err := resolve(row.ID, row.Tier, row.Variant)
		if err != nil {
			t.Errorf("PlacementRouterKey(%q, %q): %v", row.ID, row.Tier, err)
			continue
		}
		if got != row.Key {
			t.Errorf("PlacementRouterKey(%q, %q) = %q, want %q", row.ID, row.Tier, got, row.Key)
		}
	}
	for _, row := range fixture.Invalid {
		if got, err := resolve(row.ID, row.Tier, row.Variant); err == nil {
			t.Errorf("PlacementRouterKey(%q, %q) = %q, want an error (%s)", row.ID, row.Tier, got, row.Why)
		}
	}
}

// Every tier the repository manifest declares has to form a legal, unique router
// key, and its name has to agree with its window.
func TestRepositoryManifestPlacementsFormUniqueRouterKeys(t *testing.T) {
	data, err := os.ReadFile(filepath.Join("..", "..", "config", "models.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	var manifest modelManifest
	if err := yaml.Unmarshal(data, &manifest); err != nil {
		t.Fatal(err)
	}
	ids := make(map[string]struct{}, len(manifest.Models))
	keys := make(map[string]string)
	tiered := 0
	for _, model := range manifest.Models {
		ids[model.ID] = struct{}{}
		if len(model.Placements) == 0 {
			continue
		}
		tiered++
		if len(model.Placements) < 2 {
			t.Errorf("%s declares %d placement(s); tiers need at least 2", model.ID, len(model.Placements))
		}
		previous := 0
		for _, placement := range model.Placements {
			if placement.ContextTokens == nil || placement.Resources.Provenance == "" {
				t.Errorf("%s placement %q lacks context_tokens or resources.provenance", model.ID, placement.Name)
				continue
			}
			tokens := *placement.ContextTokens
			if want := fmt.Sprintf("%dk", tokens/1024); tokens%1024 != 0 || placement.Name != want {
				t.Errorf("%s placement %q does not match context_tokens %d (want %q)", model.ID, placement.Name, tokens, want)
			}
			if tokens <= previous {
				t.Errorf("%s placements are not ascending at %q", model.ID, placement.Name)
			}
			previous = tokens
			key, err := PlacementRouterKey(model.ID, placement.Name)
			if err != nil {
				t.Errorf("%s placement %q: %v", model.ID, placement.Name, err)
				continue
			}
			if other, taken := keys[key]; taken {
				t.Errorf("router key %q is formed by both %s and %s", key, other, model.ID)
			}
			keys[key] = model.ID
			for _, variant := range placement.Variants {
				full, err := variantRouterKey(key, variant.Name)
				if err != nil {
					t.Error(err)
					continue
				}
				if _, exists := keys[full]; exists {
					t.Errorf("duplicate variant key %q", full)
				}
				keys[full] = model.ID
			}
		}
	}
	if tiered == 0 {
		t.Fatal("the repository manifest declares no placements; the data slice is missing")
	}
	// A router key is also a model id to llama-swap, so it must never equal the
	// id of a model that is served on its own.
	for key, owner := range keys {
		if _, clash := ids[key]; clash {
			t.Errorf("router key %q of %s equals a model id", key, owner)
		}
	}
}
