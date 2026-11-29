package edge

import (
	"fmt"
	"regexp"
	"strings"
)

// Context tiers ("placements") are declared per model in the manifest and
// served by the router as one llama-swap model per tier, keyed
// <model id>--<tier name>, all answering to the public model id. This file only
// holds the key rule that the manifest generator (scripts/v2/Common.ps1,
// Get-V2PlacementRouterKey) and the edge must agree on. Tier selection and
// admission are a later slice (docs/adr/0024).

var (
	routerIDPattern = regexp.MustCompile(`^[a-z0-9][a-z0-9._-]{1,63}$`)
	tierNamePattern = regexp.MustCompile(`^[0-9]+k$`)
)

const routerKeySeparator = "--"

// PlacementRouterKey returns the router key of one context tier of a model.
//
// The key is itself a model id as far as llama-swap is concerned, so it has to
// satisfy the id pattern, and the separator is reserved: an id that already
// contains it could collide with another model's tier key, which is why the
// manifest semantics refuse such an id. testdata/router-keys.json is read by
// both this package's tests and Test-V2Manifest.ps1, so the two
// implementations cannot drift.
func PlacementRouterKey(id, tier string) (string, error) {
	if !routerIDPattern.MatchString(id) {
		return "", fmt.Errorf("model id %q is not a valid model id", id)
	}
	if strings.Contains(id, routerKeySeparator) {
		return "", fmt.Errorf("model id %q contains the reserved separator %q", id, routerKeySeparator)
	}
	if !tierNamePattern.MatchString(tier) {
		return "", fmt.Errorf("tier name %q of model %q is not digits followed by k", tier, id)
	}
	key := id + routerKeySeparator + tier
	if len(key) > 64 {
		return "", fmt.Errorf("router key %q is %d characters; the id pattern allows 64", key, len(key))
	}
	if !routerIDPattern.MatchString(key) {
		return "", fmt.Errorf("router key %q does not match the model id pattern", key)
	}
	return key, nil
}
