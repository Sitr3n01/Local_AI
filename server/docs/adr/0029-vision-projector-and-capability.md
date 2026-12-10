# ADR 0029: Vision is a projector in the profile and a capability the edge enforces

## Status

Proposed, 2026-12-05. Pending the owner's review, a GPU qualification and a
deployment. The mechanism ships with no model using it: no profile declares a
projector yet, so every generated command line and every client catalog is
byte-identical to what it was.

## Context

The owner asked for photos and videos in IA_SH_2's chat for 1.0 (2026-12-05).
The app side is done: it reduces a photo to at most 1536 px, turns a video into
at most 8 frames of 768 px, and sends them as OpenAI content parts
(`image_url` with a `data:` URL), each attachment preceded by a short caption.
It only offers the attachment button for a model whose `/v1/models` entry says
`capabilities.vision: true`.

On the server, nothing reads images today:

- llama.cpp reads images only through a separate projector GGUF (`mmproj`),
  passed with `--mmproj`. Without it, llama-server answers an image with a 500
  after the inference slot is already taken.
- The manifest has no place for that file, so its identity (size, SHA-256,
  source revision) could not be checked the way the weights are.
- The edge passes user content parts through untouched and has no capability
  for images, so nothing stops an image from reaching a runtime that cannot
  read it.

The two models worth testing ship a projector in the same Hugging Face
repository as their weights: `unsloth/Qwen4-35B-A3B-GGUF` (`mmproj-F16.gguf`,
899 283 200 bytes) and `unsloth/gemma-4-12B-it-qat-GGUF` (`mmproj-F16.gguf`,
175 115 840 bytes). Both were downloaded on 2026-12-05 with the owner's OK and
verified against the LFS SHA-256. The GPU night of IA_SH_2 has a `visao` step
that starts a test llama-server with each one and sends a photo and four video
frames in the app's shape.

## Decision

1. **The projector is part of the profile.** A model may declare `mmproj`:
   an `artifact` (path, bytes, sha256) and a `source` (repository, revision,
   filename, license), exactly like its weights, plus `offload` (default true).
   The generator emits `--mmproj "<path>"`, quoted like `--model`, after the
   YaRN flags and before `--jinja`, and `--no-mmproj-offload` when `offload` is
   false. Absent, nothing is emitted. The runtime flag check refuses a runtime
   whose `--help` does not list `--mmproj`.
2. **It is verified wherever the weights are.** Canary generation checks its
   size, and its hash on `-Apply` (`Assert-V2Artifact`); `Test-V2Manifest.ps1
   -VerifyArtifacts` hashes it. Final generation refuses a model with a
   projector, because the protected artifact store keeps one file per model id
   and has no record for a second one yet. That gap is deliberate: no Final is
   planned for these models, and refusing is safer than reading a user-writable
   candidate in Final.
3. **`capabilities.vision` is a qualified capability.** It is optional, absent
   means false, and true requires `mmproj` (`Assert-V2ManifestSemantics`). It is
   turned on only after `Test-V2ProfileContracts.ps1`, run with the projector
   declared, passes its image check: the server reports the vision modality in
   `/props`, and the model names the colours of a red disc on a blue background
   sent as an `image_url` part.
4. **The edge enforces it.** While `vision` is false, `validateCapabilities`
   refuses a chat message whose content carries an `image_url` (or `image`)
   part, and a Responses input item that is or carries an `input_image`, with
   `400 unsupported_feature` before a slot is reserved. `/v1/models` publishes
   `"vision": true` only when it is true, so the public list of every other
   model is unchanged. `/v1/messages` already refuses image blocks as an
   unsupported content type.
5. **Clients follow the manifest.** `New-V2ClientCatalogs.ps1` lists `image` in
   the Codex catalog's `input_modalities`, and sets the OpenCode model's
   `attachment`, exactly when `vision` is true. `Test-V2HarnessConfig.ps1`
   asserts both directions.

## Consequences

- **Turning vision on for a model is a data change plus a requalification.**
  Declaring a projector changes the runtime command (CONTRIBUTING.md), so the
  profile's contracts run again with it, and the image check runs in the same
  pass. With `offload: true` the projector takes VRAM (roughly its file size)
  and the tier resources must be measured with it loaded; with `offload: false`
  it lives in host memory, image encoding is slower, and the VRAM envelope is
  unchanged.
- **The context estimate prices an image by the model.** The edge does not
  decode images, so the optional profile field `image_tokens` (1 to 16384) states
  the prompt tokens one image costs, the worst measured case at the sizes clients
  send (Gemma 4 12B QAT 320, Qwen 4 35B A3B 1792). Without it the edge assumes
  2048. Too high buys reloads at a larger tier; too low is recovered by the
  overflow retry.
- **Video stays a client concern.** The edge and llama-server only ever see
  images; IA_SH_2 extracts the frames.
- **The request size limit applies.** Images travel base64 in the JSON body,
  under the edge's `DefaultMaxWireBytes` (16 MiB). IA_SH_2 caps a message at
  8 MB of images and a request at 11 MiB, turning older images into a text note.
- **Nothing changes until a profile declares a projector.** Today no profile
  does.
