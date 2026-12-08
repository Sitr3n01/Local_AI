# Eigent model roster: operator-requested enablement

Date: 2026-11-27, America/Sao_Paulo.

The owner explicitly requested availability in the active installation without
new inference qualification. This change enables the HauhauCS Agent profile,
Gemma and Qwen Huge. It does not claim that their previous qualification failures
have been resolved, or that tool argument accuracy has been newly validated.

## Deployment target

The existing client endpoint is `http://127.0.0.1:18090/v1`, internally named
Canary. This update uses that existing deployment, with the project's normal
transaction, drain, integrity checks and rollback. It does not create a Final
deployment on port 8090 or change client endpoints. Existing binary version
`v2-canary-20261127.1` is retained because only model configuration changes.

## HauhauCS profile

New ID: `qwen38-27b-hauhaucs-agent-128k`.

Source: https://huggingface.co/HauhauCS/Qwen3.8-27B-Uncensored-HauhauCS-Aggressive-MTP-GGUF

Pinned revision: `993a5971fda8f30dd1b7eb2654792ba4415c7460`.

Artifact: `Qwen3.8-27B-Uncensored-HauhauCS-Aggressive-Q3_K_P.gguf`.

Size: 13,441,058,944 bytes.

SHA256: `582b80812df428af61cd77891c703b4f0ac388fc22759a159a6c408886ba7a2b`.

The repository has no UD-Q3_K_XL artifact matching the existing Agent. Q3_K_P
was selected from the same quantization range. All runtime launch parameters
are cloned from `qwen38-27b-agent-128k`: ROCm runtime, 131072 context, output
8192, KV q4_0/q4_0, 4096 MiB RAM cache, one slot, batch 2048, ubatch 288,
99 GPU layers, 8 threads and CPU FFN override for blocks 60-63. Embedded MTP
tensors do not enable speculation; no FastMTP runtime or sidecar is installed.

Resource admission estimates are the existing profile's estimates plus the
positive artifact size difference (rounded up to 0.01 GiB): VRAM 11.67 GiB,
commit 13.66 GiB and RAM 13.55 GiB. These are estimates, not measurements.
Capacity admission remains enabled.

## Existing models

`gemma4-12b-qat-ud-q4xl-256k` and `qwen36-35b-a3b-huge-256k` are marked
enabled and advertise function calling at the owner's request. Their launch
parameters are unchanged. Huge still advertises Responses=false; Eigent uses
Chat Completions. Earlier reports remain valid historical evidence, and the
capability flag change is an owner override rather than a new passing result.

## Eigent

All five profiles use the existing local llama.cpp provider. The global default
stays `qwen38-27b-agent-128k`. Effort limits are Low 512, Medium 1024, High 2048,
XHigh 4096 and Max 6144 reasoning tokens, within a total output limit of 8192.
The adapter applies only to the five named profiles on loopback port 18090.

## Validation scope

Artifact SHA256 and size, manifest schema/semantics, exact launch-profile
comparison, generated configuration, deployment health and client registration
are checked. No new model inference, tools benchmark or quality qualification
is performed for the three newly enabled profiles.
