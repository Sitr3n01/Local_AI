#!/usr/bin/env python3
"""Self-test for fixed request shaping in the qualification scripts (card S9).

No GPU, no llama-server, no edge: a loopback fake records the headers every
request carries and answers with whatever X-CIA response headers a case needs.

Four things are pinned here.

The tier a run asks for. It is the --context-tier the operator named, else the
model's largest non-experimental placement in the manifest; a model without
placements sends no X-CIA-Context; "auto" and a tier the model does not have
are refused before anything is sent, because the edge would serve both as auto.

The two request headers, byte for byte, on every request each script makes:
POST, streamed POST and GET alike. `v=1` is in the value because without it the
edge ignores the header and falls back to apply=fill.

The validity rule. A request the edge served from another tier, served without
saying which tier, or shaped with a sampling set, preset fields or header fields
this run never sent, is an invalid measurement. A response with none of the
headers came from a direct llama-server or an older edge and is valid.

The marking, end to end. qualify.py marks the row and the run, edge_contract.py
turns PASS/FAIL into INVALID, responses_contract.py and edge_overhead.py fail
the run, and every report says which tier and sampling actually served it.

Run: python test_cia_shaping.py
"""
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import cia_shaping as SH            # noqa: E402
import edge_contract as EC          # noqa: E402
import edge_overhead as EO          # noqa: E402
import qualify as Q                 # noqa: E402
import responses_contract as RC     # noqa: E402

CLEAN = "mode=chat, set=-, header=-, body=temperature+top_p+max_tokens, preset=-"
FILLED = "mode=chat, set=thinking, header=-, body=temperature+max_tokens, preset=top_p+top_k+min_p"


def edge_headers(tier="64k", applied=CLEAN, event="none", window=None):
    headers = {}
    if tier is not None:
        headers["X-CIA-Context-Tier"] = tier
        headers["X-CIA-Context-Window"] = str(window or int(tier[:-1]) * 1024)
        headers["X-CIA-Context-Event"] = event
    if applied is not None:
        headers["X-CIA-Sampling-Applied"] = applied
    return headers


SYNTHETIC_MANIFEST = {
    "schema_version": 1,
    "models": [
        {"id": "tiered", "context_tokens": 131072, "placements": [
            {"name": "32k", "context_tokens": 32768},
            {"name": "64k", "context_tokens": 65536},
            {"name": "128k", "context_tokens": 131072}]},
        {"id": "with-experimental", "context_tokens": 262144, "placements": [
            {"name": "32k", "context_tokens": 32768},
            {"name": "256k", "context_tokens": 262144},
            {"name": "1024k", "context_tokens": 1048576, "experimental": True}]},
        {"id": "untiered", "context_tokens": 32768},
    ],
}


# --------------------------------------------------------------------------
# fake endpoint
# --------------------------------------------------------------------------

class FakeEndpoint:
    """Loopback server that records requests and answers like llama-server or the edge."""

    def __init__(self, response_headers=None):
        self.response_headers = response_headers or {}
        self.requests = []
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            # HTTP/1.0: one request per connection, so a client that hangs up
            # after its response is not a reset on the server thread.
            def log_message(self, *args):
                pass

            def _record(self, body=None):
                owner.requests.append({
                    "method": self.command, "path": self.path,
                    "headers": dict((k.lower(), v) for k, v in self.headers.items()),
                    "body": body})

            def _send(self, status, payload, content_type="application/json", extra=True):
                raw = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
                self.send_response(status)
                self.send_header("Content-Type", content_type)
                self.send_header("Content-Length", str(len(raw)))
                if extra:
                    for name, value in owner.response_headers.items():
                        self.send_header(name, value)
                self.end_headers()
                self.wfile.write(raw)

            def do_GET(self):
                self._record()
                if self.path == "/health":
                    self._send(200, {"status": "ok"}, extra=False)
                elif self.path == "/props":
                    self._send(200, {"n_ctx": 32768}, extra=False)
                elif self.path == "/v1/models":
                    self._send(200, {"data": [{"id": "tiered"}]}, extra=False)
                else:
                    self._send(404, {"error": "not found"}, extra=False)

            def do_POST(self):
                length = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(length) or b"{}")
                self._record(body)
                if self.path not in ("/v1/chat/completions", "/v1/responses"):
                    # The edge sets X-CIA-Sampling-Applied before it refuses.
                    self._send(404, {"error": {"code": "not_found"}})
                    return
                if self.path == "/v1/responses":
                    self._send(200, {
                        "object": "response", "id": "fake", "status": "completed",
                        "usage": {"input_tokens": 4, "output_tokens": 1},
                        "output": [{"type": "message", "content": [
                            {"type": "output_text", "text": "READY"}]}]})
                    return
                if body.get("stream"):
                    events = [
                        {"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {
                            "name": "run_tests", "arguments": "{\"package\":\"x\"}"}}]}}]},
                        {"choices": [{"delta": {}, "finish_reason": "tool_calls"}]},
                    ]
                    raw = b"".join(b"data: " + json.dumps(e).encode() + b"\n\n" for e in events)
                    self._send(200, raw + b"data: [DONE]\n\n", content_type="text/event-stream")
                    return
                self._send(200, {
                    "choices": [{"message": {"role": "assistant",
                                             "content": "{\"language\": \"go\"}"},
                                 "finish_reason": "stop"}],
                    "usage": {"prompt_tokens": 5, "completion_tokens": 3},
                    "timings": {"prompt_n": 5, "prompt_ms": 1.0, "predicted_n": 3,
                                "predicted_ms": 2.0, "predicted_per_second": 1500.0}})

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = "http://127.0.0.1:%d" % self.server.server_port
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()


class TempDir:
    def __enter__(self):
        self.path = tempfile.mkdtemp(prefix="cia-shaping-")
        return self.path

    def __exit__(self, *exc):
        shutil.rmtree(self.path, ignore_errors=True)


def write_manifest(directory):
    path = os.path.join(directory, "models.yaml")
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(SYNTHETIC_MANIFEST, handle)
    return path


def read_json(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def run_script(name, *arguments):
    return subprocess.run([sys.executable, "-B", os.path.join(HERE, name)] + list(arguments),
                          capture_output=True, text=True, timeout=120)


# --------------------------------------------------------------------------
# the tier
# --------------------------------------------------------------------------

class TierResolutionTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.mkdtemp(prefix="cia-shaping-")
        self.manifest = write_manifest(self.directory)

    def tearDown(self):
        shutil.rmtree(self.directory, ignore_errors=True)

    def resolve(self, model, requested=None):
        return SH.resolve_context_tier(model, requested, self.manifest)

    def test_default_is_the_largest_non_experimental_placement(self):
        self.assertEqual(self.resolve("tiered")["tier"], "128k")
        self.assertEqual(self.resolve("tiered")["source"], "manifest")
        resolved = self.resolve("with-experimental")
        self.assertEqual(resolved["tier"], "256k", "auto-style defaults never pick 1M")
        self.assertFalse(resolved["experimental"])

    def test_model_without_placements_sends_no_context_header(self):
        resolved = self.resolve("untiered")
        self.assertIsNone(resolved["tier"])
        self.assertEqual(resolved["source"], "none")
        self.assertNotIn(SH.CONTEXT_HEADER, SH.request_headers(resolved["tier"]))
        # Its one window may still be named explicitly, and nothing else may.
        self.assertEqual(self.resolve("untiered", "32k")["tier"], "32k")
        with self.assertRaises(SH.TierError):
            self.resolve("untiered", "64k")

    def test_explicit_tier_is_checked_against_the_model(self):
        self.assertEqual(self.resolve("tiered", "64K ")["tier"], "64k")
        self.assertEqual(self.resolve("tiered", "64k")["source"], "argument")
        experimental = self.resolve("with-experimental", "1024k")
        self.assertEqual(experimental["tier"], "1024k")
        self.assertTrue(experimental["experimental"])
        for bad in ("256k", "auto", "AUTO", "huge", "64", "k"):
            with self.assertRaises(SH.TierError, msg=bad):
                self.resolve("tiered", bad)

    def test_alias_outside_the_manifest_sends_only_what_was_named(self):
        self.assertIsNone(self.resolve("local")["tier"])
        self.assertEqual(self.resolve("local", "64k")["tier"], "64k")
        with self.assertRaises(SH.TierError):
            self.resolve("local", "auto")

    def test_explicit_manifest_that_cannot_be_read_is_an_error(self):
        with self.assertRaises(OSError):
            SH.resolve_context_tier("tiered", None, os.path.join(self.directory, "missing.yaml"))

    def test_router_key_names_the_tier_only_for_tiered_models(self):
        self.assertEqual(SH.router_key("tiered", self.resolve("tiered", "64k")), "tiered--64k")
        self.assertEqual(SH.router_key("untiered", self.resolve("untiered")), "untiered")
        self.assertEqual(SH.router_key("local", self.resolve("local", "64k")), "local")

    def test_repository_manifest_defaults(self):
        """Every tiered model in config/models.yaml defaults to its top stable tier."""
        manifest = SH.load_manifest(SH.DEFAULT_MANIFEST)
        tiered = 0
        for model in manifest["models"]:
            resolved = SH.resolve_context_tier(model["id"])
            placements = model.get("placements") or []
            if not placements:
                self.assertIsNone(resolved["tier"], model["id"])
                continue
            tiered += 1
            stable = [p for p in placements if not p.get("experimental")]
            top = max(stable, key=lambda p: p["context_tokens"])
            self.assertEqual(resolved["tier"], top["name"], model["id"])
            # The model-level window is that tier (Assert-V2ModelPlacements).
            self.assertEqual(SH.tier_name_for(model["context_tokens"]), top["name"], model["id"])
        self.assertGreater(tiered, 0, "the manifest has no tiered model to check")


# --------------------------------------------------------------------------
# what the edge says it did
# --------------------------------------------------------------------------

class ObservationTests(unittest.TestCase):
    def test_request_headers_are_exact(self):
        self.assertEqual(SH.request_headers("64k"),
                         {"X-CIA-Sampling": "v=1, apply=none", "X-CIA-Context": "64k"})
        self.assertEqual(SH.request_headers(None), {"X-CIA-Sampling": "v=1, apply=none"})

    def test_direct_runtime_is_valid_and_not_reported(self):
        item = SH.observe("64k", {}, status=200)
        self.assertTrue(item["valid"])
        self.assertFalse(item["edge_reported"])
        self.assertIsNone(item["served_tier"])

    def test_requested_tier_with_body_sampling_only_is_valid(self):
        item = SH.observe("64k", edge_headers("64k", event="grow"), status=200)
        self.assertTrue(item["valid"], item)
        self.assertEqual(item["served_tier"], "64k")
        self.assertEqual(item["served_window"], 65536)
        self.assertEqual(item["context_event"], "grow")
        self.assertEqual(item["sampling_applied"], CLEAN)

    def test_other_tier_is_invalid(self):
        item = SH.observe("64k", edge_headers("128k"), status=200)
        self.assertFalse(item["valid"])
        self.assertIn("served by tier 128k, asked for 64k", item["invalid_reasons"])

    def test_retry_grow_is_invalid_because_the_tier_changed(self):
        item = SH.observe("32k", edge_headers("64k", event="retry-grow"), status=200)
        self.assertFalse(item["valid"])

    def test_card_sampling_is_invalid(self):
        item = SH.observe("64k", edge_headers("64k", applied=FILLED), status=200)
        self.assertFalse(item["valid"])
        self.assertIn("sampling set thinking applied", item["invalid_reasons"])
        self.assertIn("preset fields applied: top_p+top_k+min_p", item["invalid_reasons"])
        header_fields = "mode=agent, set=-, header=temperature, body=-, preset=-"
        self.assertFalse(SH.observe(None, edge_headers("64k", applied=header_fields))["valid"])

    def test_sampling_is_checked_without_a_requested_tier(self):
        self.assertFalse(SH.observe(None, edge_headers("32k", applied=FILLED), status=200)["valid"])
        self.assertTrue(SH.observe(None, edge_headers("32k"), status=200)["valid"])

    def test_served_without_tier_is_invalid_but_a_refusal_is_not(self):
        only_sampling = edge_headers(tier=None)
        self.assertFalse(SH.observe("64k", only_sampling, status=200)["valid"])
        # A 429 or a capability 400 is answered before any tier is chosen.
        self.assertTrue(SH.observe("64k", only_sampling, status=429)["valid"])

    def test_tier_without_sampling_report_is_invalid(self):
        self.assertFalse(SH.observe("64k", edge_headers("64k", applied=None), status=200)["valid"])

    def test_header_names_are_case_insensitive(self):
        lowered = dict((k.lower(), v) for k, v in edge_headers("128k").items())
        self.assertFalse(SH.observe("64k", lowered, status=200)["valid"])

    def test_shared_case_table(self):
        """shaping-cases.json is also what Test-V2RequestShaping.ps1 checks."""
        cases = read_json(os.path.join(HERE, "shaping-cases.json"))["cases"]
        self.assertGreaterEqual(len(cases), 10)
        for case in cases:
            item = SH.observe(case["requested_tier"], case["headers"], status=case["status"])
            self.assertEqual(item["valid"], case["valid"], (case["name"], item["invalid_reasons"]))
            for reason in case.get("reasons", []):
                self.assertIn(reason, item["invalid_reasons"], case["name"])
            for field in ("edge_reported", "served_tier", "served_window"):
                if field in case:
                    self.assertEqual(item[field], case[field], (case["name"], field))

    def test_summary_counts_and_keeps_reasons(self):
        items = [SH.observe("64k", edge_headers("64k")), SH.observe("64k", edge_headers("128k")),
                 SH.observe("64k", {})]
        summary = SH.summarize(items)
        self.assertEqual(summary["requests"], 3)
        self.assertEqual(summary["edge_reported"], 2)
        self.assertEqual(summary["invalid"], 1)
        self.assertFalse(summary["valid"])
        self.assertEqual(summary["served_tiers"], ["64k", "128k"])
        self.assertEqual(summary["context_events"], {"none": 2})

    def test_recorder_takes_only_new_inference_requests(self):
        recorder = SH.Recorder("64k")
        self.assertIsNone(recorder.observe(edge_headers("128k"), path="/tokenize"))
        recorder.observe(edge_headers("64k"), path="/v1/chat/completions")
        self.assertEqual(recorder.take()["requests"], 1)
        recorder.observe(edge_headers("128k"), path="/v1/chat/completions")
        second = recorder.take()
        self.assertEqual(second["requests"], 1)
        self.assertFalse(second["valid"])
        self.assertEqual(recorder.take()["requests"], 0)
        self.assertEqual(len(recorder.all()), 2)


# --------------------------------------------------------------------------
# the scripts, end to end against a fake
# --------------------------------------------------------------------------

class QualifyTests(unittest.TestCase):
    def assert_shaping_headers(self, requests, tier):
        self.assertTrue(requests)
        for request in requests:
            self.assertEqual(request["headers"].get("x-cia-sampling"), "v=1, apply=none",
                             request["path"])
            self.assertEqual(request["headers"].get("x-cia-context"), tier, request["path"])

    def test_every_request_carries_the_headers(self):
        with FakeEndpoint(edge_headers("64k")) as fake:
            server = Q.Server(fake.url, "tiered", context_tier="64k")
            self.assertTrue(server.wait_ready(5))
            server.props()
            server.chat([{"role": "user", "content": "hi"}], max_tokens=8)
            server.stream_chat([{"role": "user", "content": "hi"}], max_tokens=8)
            self.assert_shaping_headers(fake.requests, "64k")
            self.assertEqual({r["path"] for r in fake.requests},
                             {"/health", "/props", "/v1/chat/completions"})
            # Only the two inference requests are measurements.
            self.assertEqual(len(server.shaping.all()), 2)

    def test_untiered_run_sends_sampling_but_no_tier(self):
        with FakeEndpoint() as fake:
            server = Q.Server(fake.url, "local")
            server.chat([{"role": "user", "content": "hi"}], max_tokens=8)
            headers = fake.requests[0]["headers"]
            self.assertEqual(headers.get("x-cia-sampling"), "v=1, apply=none")
            self.assertNotIn("x-cia-context", headers)

    def test_row_and_capture_record_the_serving_tier(self):
        with TempDir() as directory, FakeEndpoint(edge_headers("128k")) as fake:
            server = Q.Server(fake.url, "tiered", capture_dir=directory, context_tier="64k")
            row = Q.run_json(server)
            self.assertFalse(row["measurement_valid"])
            self.assertEqual(row["context_shaping"]["served_tiers"], ["128k"])
            capture = read_json(os.path.join(directory, os.listdir(directory)[0]))
            self.assertEqual(capture["request_headers"]["X-CIA-Context"], "64k")
            self.assertEqual(capture["context_shaping"]["served_tier"], "128k")

    def test_http_error_is_still_observed(self):
        with FakeEndpoint(edge_headers(tier=None)) as fake:
            server = Q.Server(fake.url + "/missing", "tiered", context_tier="64k")
            with self.assertRaises(Exception):
                server.chat([{"role": "user", "content": "hi"}], max_tokens=8)
            self.assertEqual(server.shaping.all()[0]["status"], 404)

    def run_main(self, response_headers, *extra):
        with TempDir() as directory, FakeEndpoint(response_headers) as fake:
            out = os.path.join(directory, "report.json")
            result = run_script("qualify.py", "--base-url", fake.url, "--alias", "tiered",
                                "--manifest", write_manifest(directory), "--label", "t",
                                "--workdir", os.path.join(directory, "work"), "--out", out,
                                "--suites", "chat,json", *extra)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            report = read_json(out)
            return report, fake.requests, result

    def test_main_records_the_manifest_tier_and_a_valid_run(self):
        report, requests, _ = self.run_main(edge_headers("128k"))
        self.assert_shaping_headers(requests, "128k")
        shaping = report["context_shaping"]
        self.assertEqual(shaping["requested_tier"], "128k")
        self.assertEqual(shaping["tier_source"], "manifest")
        self.assertEqual(shaping["request_headers"],
                         {"X-CIA-Sampling": "v=1, apply=none", "X-CIA-Context": "128k"})
        self.assertEqual(shaping["served_tiers"], ["128k"])
        self.assertEqual(shaping["sampling_applied"], [CLEAN])
        self.assertTrue(report["measurement_valid"])
        self.assertTrue(report["suites"]["json"]["measurement_valid"])
        self.assertEqual(report["suites"]["chat"]["invalid_measurements"], 0)

    def test_main_marks_a_run_served_by_another_tier(self):
        report, requests, result = self.run_main(edge_headers("128k"), "--context-tier", "64k")
        self.assert_shaping_headers(requests, "64k")
        self.assertFalse(report["measurement_valid"])
        self.assertEqual(report["context_shaping"]["tier_source"], "argument")
        self.assertEqual(report["suites"]["chat"]["invalid_measurements"],
                         report["suites"]["chat"]["total"])
        self.assertFalse(report["suites"]["json"]["measurement_valid"])
        self.assertIn("INVALID MEASUREMENT", result.stderr)

    def test_main_marks_card_sampling(self):
        report, _, _ = self.run_main(edge_headers("128k", applied=FILLED))
        self.assertFalse(report["measurement_valid"])
        self.assertIn("preset fields applied: top_p+top_k+min_p",
                      report["context_shaping"]["invalid_reasons"])

    def test_main_refuses_auto_before_sending_anything(self):
        with TempDir() as directory, FakeEndpoint() as fake:
            result = run_script("qualify.py", "--base-url", fake.url, "--alias", "tiered",
                                "--manifest", write_manifest(directory), "--label", "t",
                                "--workdir", directory, "--out", os.path.join(directory, "r.json"),
                                "--context-tier", "auto")
            self.assertEqual(result.returncode, 2)
            self.assertIn("auto", result.stderr)
            self.assertEqual(fake.requests, [])


class EdgeContractTests(unittest.TestCase):
    def run_main(self, response_headers, *extra):
        with TempDir() as directory, FakeEndpoint(response_headers) as fake:
            out = os.path.join(directory, "contract.json")
            result = run_script("edge_contract.py", "--base-url", fake.url, "--alias", "tiered",
                                "--manifest", write_manifest(directory), "--out", out,
                                "--only", "developer_role,streaming_tool_call", *extra)
            return read_json(out), fake.requests, result

    def test_every_request_and_the_stream_carry_the_headers(self):
        report, requests, _ = self.run_main(edge_headers("128k"))
        self.assertEqual({r["path"] for r in requests}, {"/v1/models", "/v1/chat/completions"})
        for request in requests:
            self.assertEqual(request["headers"].get("x-cia-sampling"), "v=1, apply=none")
            self.assertEqual(request["headers"].get("x-cia-context"), "128k")
        self.assertTrue(any(r["body"] and r["body"].get("stream") for r in requests))
        self.assertTrue(report["measurement_valid"])
        self.assertNotEqual(report["verdict"], "INVALID")
        for probe in report["probes"].values():
            self.assertEqual(probe["context_shaping"]["served_tiers"], ["128k"])
            self.assertEqual(probe["context_shaping"]["requests"], 1)

    def test_other_tier_turns_the_verdict_into_invalid(self):
        report, _, result = self.run_main(edge_headers("128k"), "--context-tier", "64k")
        self.assertEqual(report["verdict"], "INVALID")
        self.assertEqual(report["invalid_measurements"], 2)
        self.assertFalse(report["probes"]["streaming_tool_call"]["measurement_valid"])
        self.assertNotEqual(result.returncode, 0)

    def test_card_sampling_turns_the_verdict_into_invalid(self):
        report, _, _ = self.run_main(edge_headers("128k", applied=FILLED))
        self.assertEqual(report["verdict"], "INVALID")

    def test_direct_runtime_keeps_its_verdict(self):
        report, _, _ = self.run_main({})
        self.assertTrue(report["measurement_valid"])
        self.assertEqual(report["context_shaping"]["edge_reported"], 0)
        self.assertIn(report["verdict"], ("PASS", "FAIL"))


class ResponsesAndOverheadTests(unittest.TestCase):
    def test_responses_endpoint_sends_headers_and_records_the_tier(self):
        with FakeEndpoint(edge_headers("128k")) as fake:
            endpoint = RC.Endpoint(fake.url, "synthetic", 5, context_tier="64k")
            status, parsed, metadata = endpoint.post({"model": "tiered", "input": "x"})
            self.assertEqual(status, 200)
            headers = fake.requests[0]["headers"]
            self.assertEqual(headers.get("x-cia-sampling"), "v=1, apply=none")
            self.assertEqual(headers.get("x-cia-context"), "64k")
            self.assertFalse(metadata["context_shaping"]["valid"])
            self.assertNotIn("synthetic", json.dumps(metadata))

    def test_responses_main_is_invalid_when_another_tier_serves(self):
        with TempDir() as directory, FakeEndpoint(edge_headers("128k")) as fake:
            out = os.path.join(directory, "responses.json")
            environment = dict(os.environ, CIA_LOCAL_API_KEY="synthetic")
            result = subprocess.run(
                [sys.executable, "-B", os.path.join(HERE, "responses_contract.py"),
                 "--base-url", fake.url, "--model", "tiered", "--out", out,
                 "--manifest", write_manifest(directory), "--context-tier", "64k"],
                capture_output=True, text=True, timeout=120, env=environment)
            report = read_json(out)
            # The fake does not stream Responses, so the run stops at the second
            # check; what it measured before that is still judged.
            self.assertEqual(report["verdict"], "INVALID")
            self.assertFalse(report["passed"])
            self.assertFalse(report["measurement_valid"])
            self.assertEqual(report["context_shaping"]["requested_tier"], "64k")
            self.assertGreaterEqual(report["context_shaping"]["invalid"], 1)
            self.assertIn("served by tier 128k, asked for 64k",
                          report["context_shaping"]["invalid_reasons"])
            self.assertNotEqual(result.returncode, 0)

    def test_overhead_sample_observes_the_edge(self):
        with FakeEndpoint(edge_headers("128k", applied=FILLED)) as fake:
            endpoint = RC.Endpoint(fake.url, "synthetic", context_tier="128k")
            row = EO.sample(endpoint, {"model": "tiered", "messages": []})
            self.assertEqual(fake.requests[0]["headers"].get("x-cia-context"), "128k")
            self.assertFalse(row["context_shaping"]["valid"])

    def test_overhead_summary_fails_on_an_invalid_edge_sample(self):
        valid = {"valid": True}
        pairs = [{"direct": {"elapsed_ms": 1000, "compute_ms": 990, "output_tokens": 50},
                  "edge": {"elapsed_ms": 1002, "compute_ms": 990, "output_tokens": 50,
                           "context_shaping": valid}} for _ in range(30)]
        self.assertTrue(EO.summarize(pairs)["passed"])
        pairs[7]["edge"]["context_shaping"] = {"valid": False}
        summary = EO.summarize(pairs)
        self.assertFalse(summary["passed"])
        self.assertEqual(summary["invalid_edge_samples"], 1)
        self.assertFalse(summary["measurement_valid"])


if __name__ == "__main__":
    unittest.main()
