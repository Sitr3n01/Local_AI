"""Fixed request shaping for benchmarks and qualification (backlog card S9).

The edge built on feat/context-tiers-edge shapes every inference request: by
default it fills in the sampling the client did not send from the model's own
card (`X-CIA-Sampling` with `apply=fill`) and chooses the context tier itself
(`X-CIA-Context: auto`). A campaign that let it would measure the card and the
tier policy rather than the model, and would stop being comparable with every
campaign before it. So every script in this folder that can reach the edge
sends, on every request:

  X-CIA-Sampling: v=1, apply=none   the request's own sampling, nothing filled in
  X-CIA-Context:  <tier>            one fixed tier for the whole run

and records what the edge says it did (`X-CIA-Context-Tier`,
`X-CIA-Context-Window`, `X-CIA-Context-Event`, `X-CIA-Sampling-Applied`). A
request the edge served from another tier, or shaped with the card's sampling,
is an invalid measurement and is marked as one; it is never silently scored.

A direct llama-server ignores both request headers and sends none of the
response headers, so the same scripts keep working against a direct port: the
run is then recorded as not reported by an edge, which is not a defect.

The tier defaults to the model's largest non-experimental placement in the
manifest (`config/models.yaml`). A model without placements has no tiers to
pick from and sends no `X-CIA-Context`. The contract is
`docs/CONTRATO-PERFIS.md` in the IA_SH_2 repository.

Standard library only, like the rest of this folder.
"""
import json
import os
import re

SAMPLING_HEADER = "X-CIA-Sampling"
CONTEXT_HEADER = "X-CIA-Context"
# The whole value, in the contract's stable order. `v=1` is mandatory: without
# it the edge ignores the header and falls back to `apply=fill`.
SAMPLING_NONE = "v=1, apply=none"

TIER_RESPONSE_HEADER = "X-CIA-Context-Tier"
WINDOW_RESPONSE_HEADER = "X-CIA-Context-Window"
EVENT_RESPONSE_HEADER = "X-CIA-Context-Event"
APPLIED_RESPONSE_HEADER = "X-CIA-Sampling-Applied"
RESPONSE_HEADERS = (TIER_RESPONSE_HEADER, WINDOW_RESPONSE_HEADER,
                    EVENT_RESPONSE_HEADER, APPLIED_RESPONSE_HEADER)

# The routes the edge shapes. Only these produce an observation: a GET of
# /health or a POST of /tokenize is not a measurement.
INFERENCE_PATHS = ("/v1/chat/completions", "/v1/completions", "/v1/responses",
                   "/v1/messages", "/completion")

TIER_NAME = re.compile(r"^[0-9]+k$")

DEFAULT_MANIFEST = os.path.normpath(os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "config", "models.yaml"))

# How many distinct reasons a summary keeps; the per-request observations keep
# all of them.
MAX_SUMMARY_REASONS = 20


class TierError(ValueError):
    """The requested tier cannot be sent as a fixed tier for this model."""


# --------------------------------------------------------------------------
# the tier
# --------------------------------------------------------------------------

def tier_name_for(tokens):
    """The contract's name for a window: 65536 tokens is "64k"."""
    try:
        tokens = int(tokens)
    except (TypeError, ValueError):
        return None
    return "%dk" % (tokens // 1024) if tokens > 0 else None


def load_manifest(path):
    """The manifest is JSON written into a .yaml file, so json reads it."""
    with open(path, encoding="utf-8-sig") as handle:
        return json.load(handle)


def find_model(manifest, model_id):
    for model in (manifest or {}).get("models") or []:
        if model.get("id") == model_id:
            return model
    return None


def model_tiers(model):
    """The model's placements as (name, context_tokens, experimental), ascending."""
    tiers = []
    for placement in model.get("placements") or []:
        tiers.append((str(placement.get("name")), int(placement.get("context_tokens") or 0),
                      bool(placement.get("experimental", False))))
    return sorted(tiers, key=lambda tier: tier[1])


def default_tier(model):
    """The largest non-experimental placement, or None for a model without any."""
    stable = [tier for tier in model_tiers(model) if not tier[2]]
    return stable[-1][0] if stable else None


def resolve_context_tier(model_id, requested=None, manifest_path=None):
    """Decides the one tier a run sends in X-CIA-Context.

    Returns {"tier", "source", "model_in_manifest", "tiered", "experimental"}.
    `tier` is None when no header is to be sent; `tiered` says the model has
    placements, so the router serves the tier under router_key(). `source` is "argument" (the caller named
    it), "manifest" (the model's largest non-experimental placement) or "none".

    Refuses "auto", because a run that lets the edge choose is exactly what this
    module exists to prevent, and refuses a tier the model in the manifest does
    not have, because the edge would quietly serve it as auto.
    """
    requested = (requested or "").strip().lower()
    if requested == "auto":
        raise TierError("X-CIA-Context: auto lets the edge choose the tier; name one tier instead")
    if requested and not TIER_NAME.match(requested):
        raise TierError("tier %r is not a tier name (digits followed by k, for example 64k)" % requested)

    explicit_manifest = bool(manifest_path)
    path = manifest_path or DEFAULT_MANIFEST
    try:
        manifest = load_manifest(path)
    except (OSError, ValueError):
        if explicit_manifest:
            raise
        manifest = None
    model = find_model(manifest, model_id) if manifest else None

    if model is None:
        # Not a manifest model: a direct llama-server alias ("local"), or a
        # manifest this script cannot read. Only an explicit tier is sent.
        return {"tier": requested or None, "source": "argument" if requested else "none",
                "model_in_manifest": False, "tiered": False, "experimental": False}

    tiers = model_tiers(model)
    if not tiers:
        # No placements: the edge serves the model's one window and there is
        # nothing to choose. An explicit tier must be that window's own name.
        implicit = tier_name_for(model.get("context_tokens"))
        if requested and requested != implicit:
            raise TierError("model %s has no placements; its only window is %s, not %s"
                            % (model_id, implicit or "undeclared", requested))
        return {"tier": requested or None, "source": "argument" if requested else "none",
                "model_in_manifest": True, "tiered": False, "experimental": False}

    names = [tier[0] for tier in tiers]
    if requested:
        if requested not in names:
            raise TierError("model %s has no tier %s; its tiers are %s"
                            % (model_id, requested, ", ".join(names)))
        experimental = dict((tier[0], tier[2]) for tier in tiers)[requested]
        return {"tier": requested, "source": "argument", "model_in_manifest": True,
                "tiered": True, "experimental": experimental}
    return {"tier": default_tier(model), "source": "manifest", "model_in_manifest": True,
            "tiered": True, "experimental": False}


def router_key(model_id, resolution):
    """The name the llama-swap router knows the run's tier by.

    A tiered model is one router model per tier, keyed <id>--<tier>
    (internal/edge/placements.go); anything else keeps its own id.
    """
    if resolution.get("tiered") and resolution.get("tier"):
        return "%s--%s" % (model_id, resolution["tier"])
    return model_id


def request_headers(tier):
    """The two shaping headers, as a dict to merge into a request's headers."""
    headers = {SAMPLING_HEADER: SAMPLING_NONE}
    if tier:
        headers[CONTEXT_HEADER] = tier
    return headers


# --------------------------------------------------------------------------
# what the edge says it did
# --------------------------------------------------------------------------

def _header_map(headers):
    """Case-insensitive view of an http.client.HTTPMessage, a dict or None."""
    if headers is None:
        return {}
    items = headers.items() if hasattr(headers, "items") else headers
    return dict((str(name).lower(), str(value).strip()) for name, value in items)


def parse_applied(value):
    """Reads `mode=<m>, set=<s>, header=<a+b>, body=<c>, preset=<d>`.

    Field lists are joined by "+" and "-" means none. Returns None for a missing
    header, so "not reported" stays distinct from "reported as nothing".
    """
    if value is None:
        return None
    parsed = {"mode": None, "set": None, "header": [], "body": [], "preset": []}
    for part in value.split(","):
        key, sep, item = part.partition("=")
        key, item = key.strip().lower(), item.strip()
        if not sep or key not in parsed:
            continue
        if key in ("mode", "set"):
            parsed[key] = None if item in ("", "-") else item
        else:
            parsed[key] = [] if item in ("", "-") else [name for name in item.split("+") if name]
    return parsed


def observe(requested_tier, headers, status=None, path=None, tag=None):
    """One request's shaping, from its response headers, with a validity verdict.

    Invalid when, and only when, there is evidence of it:
      - the edge reported a tier other than the one requested;
      - the edge answered 2xx without reporting the tier, so the tier that
        served it is unknown;
      - the edge reported applied sampling: a named sampling set, preset
        fields, or header fields this run never sent;
      - the edge reported the tier but not the sampling it applied.
    A response that carries none of the four headers came from something that
    does not shape (a direct llama-server, an older edge) and is valid.
    """
    found = _header_map(headers)
    served = found.get(TIER_RESPONSE_HEADER.lower())
    window = found.get(WINDOW_RESPONSE_HEADER.lower())
    event = found.get(EVENT_RESPONSE_HEADER.lower())
    applied_raw = found.get(APPLIED_RESPONSE_HEADER.lower())
    applied = parse_applied(applied_raw)
    try:
        window = int(window) if window is not None else None
    except ValueError:
        window = None
    edge_reported = any(name.lower() in found for name in RESPONSE_HEADERS)
    served_ok = status is None or 200 <= int(status) < 300

    reasons = []
    if requested_tier and served and served != requested_tier:
        reasons.append("served by tier %s, asked for %s" % (served, requested_tier))
    if requested_tier and edge_reported and served_ok and not served:
        reasons.append("the edge served it without reporting the tier")
    if applied is not None:
        if applied["set"]:
            reasons.append("sampling set %s applied" % applied["set"])
        if applied["preset"]:
            reasons.append("preset fields applied: %s" % "+".join(applied["preset"]))
        if applied["header"]:
            reasons.append("header fields applied that this run never sent: %s"
                           % "+".join(applied["header"]))
    elif served:
        reasons.append("the edge reported the tier but not the sampling it applied")

    observation = {
        "requested_tier": requested_tier,
        "served_tier": served,
        "served_window": window,
        "context_event": event,
        "sampling_applied": applied_raw,
        "edge_reported": edge_reported,
        "valid": not reasons,
        "invalid_reasons": reasons,
    }
    if status is not None:
        observation["status"] = int(status)
    if path:
        observation["path"] = path
    if tag:
        observation["tag"] = tag
    return observation


def summarize(observations, requested_tier=None):
    """Folds observations into one verdict for a row, a suite or a run."""
    observations = [item for item in observations if item]
    events = {}
    tiers = []
    applied = []
    reasons = []
    invalid = 0
    for item in observations:
        if item.get("context_event"):
            events[item["context_event"]] = events.get(item["context_event"], 0) + 1
        if item.get("served_tier") and item["served_tier"] not in tiers:
            tiers.append(item["served_tier"])
        if item.get("sampling_applied") and item["sampling_applied"] not in applied:
            applied.append(item["sampling_applied"])
        if not item.get("valid", True):
            invalid += 1
            for reason in item.get("invalid_reasons") or []:
                if reason not in reasons and len(reasons) < MAX_SUMMARY_REASONS:
                    reasons.append(reason)
    summary = {
        "requests": len(observations),
        "edge_reported": sum(1 for item in observations if item.get("edge_reported")),
        "served_tiers": tiers,
        "context_events": events,
        "sampling_applied": applied,
        "invalid": invalid,
        "invalid_reasons": reasons,
        "valid": invalid == 0,
    }
    if requested_tier is not None:
        summary["requested_tier"] = requested_tier
    return summary


def run_record(resolution, observations):
    """The block a report carries: what was asked for, how, and what came back."""
    tier = resolution.get("tier")
    record = {
        "requested_tier": tier,
        "tier_source": resolution.get("source"),
        "tier_experimental": bool(resolution.get("experimental")),
        "model_in_manifest": bool(resolution.get("model_in_manifest")),
        "request_headers": request_headers(tier),
    }
    record.update(summarize(observations))
    return record


class Recorder:
    """Keeps one run's observations for the scripts that issue requests.

    `observe` records a response; `take` hands back, and forgets, the
    observations since the previous `take`, which is how each result row gets
    exactly the requests that produced it; `all` is every observation of the
    run.
    """

    def __init__(self, tier):
        self.tier = tier
        self._all = []
        self._pending = []

    def headers(self):
        return request_headers(self.tier)

    def observe(self, headers, status=None, path=None, tag=None):
        if path is not None and path not in INFERENCE_PATHS:
            return None
        item = observe(self.tier, headers, status=status, path=path, tag=tag)
        self._all.append(item)
        self._pending.append(item)
        return item

    def take(self):
        pending, self._pending = self._pending, []
        return summarize(pending)

    def all(self):
        return list(self._all)
