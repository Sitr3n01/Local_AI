# Contributing

Security problems are not reported through issues or pull requests: follow
[SECURITY.md](SECURITY.md). Everyone taking part follows the
[code of conduct](CODE_OF_CONDUCT.md).

The repository has two parts: the server in `server/` (Go, PowerShell) and the
desktop app in `app/` (Rust, Tauri 2). The rules below are the server's unless
a section says otherwise. Both parts share these:

- Tests never need a GPU, a model or a running server: the app's engine and
  memory tests run against `app/crates/mock-llm`, and the server's against fakes
  (`httptest`, disposable pipes). Live tests are `#[ignore]` and opt-in.
- No secrets, tokens, personal data or screenshots with real data in a commit.
  Keys live in the Windows Credential Manager; tests use fake values.
- Models, runtimes and installers are pinned by exact version and SHA-256.
- Instructions for coding agents (`AGENTS.md`, `CLAUDE.md`) and editor or agent
  settings are kept on each machine and are not versioned.

## Principles

- Keep the server local-only, stateless, fail-closed, and independent from harness agent logic.
- Keep the app's permissions and memory grants failing closed, and its tests off the GPU and the real server (`mock-llm`).
- Prefer an upstream capability to custom protocol translation.
- Never mix unrelated user work into a change.

## Repository hygiene

Do not commit:

- GGUF weights, runtime/release binaries, generated installation files, caches, logs, state, or dumps.
- Real prompts or responses — anything a user, harness, or session produced.
- Credentials, authorization headers, cookies, user session material, or private filesystem captures.
- Unpinned download URLs such as `latest` or a mutable branch revision.

Evaluation evidence (`server/benchmarks/`, and the `evidence-*` release archives
it indexes) is the one place model output belongs.
It is generated from the synthetic fixtures in `server/scripts/v2/eval/`, so it may
hold those fixtures' prompts and the models' answers to them, and nothing else.

Models and runtimes are external artifacts referenced by exact path, byte size, SHA-256, source revision, and license in `server/config/models.yaml`.

## Development workflow

1. State the behavior and security boundary being changed.
2. Add or update unit/contract tests first for protocol or policy changes.
3. Keep public error shapes deterministic and content-free.
4. Run formatting, static analysis, vulnerability checks, manifest validation, and tests.
5. Update the changelog and an ADR when a trust boundary, public API, autonomy rule, deployment mechanism, or compatibility promise changes.

Local checks for the server, in `server/`:

```powershell
.\scripts\v2\Test-V2Manifest.ps1
gofmt -l .
go test ./...
go vet ./...
staticcheck ./...
govulncheck ./...

# Monitor page
cd frontend; npm ci; npm run lint:monitor; npm run test:monitor
```

For the app, in `app/`:

```powershell
cargo fmt --all --check
cargo build -p central-mcp
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`gofmt -l` lists files that need formatting; run `gofmt -w` on them and review
the result before committing. The race detector needs cgo, so CI runs
`go test -race ./...` on Linux; run it under WSL, or on Windows with
`CGO_ENABLED=1` and a C compiler on `PATH`.

PowerShell operational scripts must be preview-only by default for generated files, credentials, scheduled tasks, ACLs, firewall rules, or process starts. State-changing behavior requires an explicit `-Apply`, `-Run`, or equivalent operator action.

## Commits

Server commits are in English. Their subjects follow [Conventional Commits](https://www.conventionalcommits.org/):
a type (`feat`, `fix`, `docs`, `test`, `refactor`, `ci`, `chore`, `bench`), an
optional scope naming the component, and an imperative summary — for example
`fix(adminpipe): bound pipe I/O by the caller and reject trailing data`. The body explains why
the change is needed and what it was measured or tested against. App commits
are in Portuguese, with a short subject and the same kind of body.

## Manifest changes (server)

- A candidate may be added to canary only.
- Final deployment requires complete qualification evidence described in `docs/MODEL_PROMOTION.md`.
- An environment may deploy several models; the router keeps at most one loaded and one inference active.
- Changing any artifact, runtime flag, context, template, quantization, or revision requires requalification.
- Generated llama-swap files are never edited as source.

## Pull requests

The pull request template asks for the evidence below. The server's five
checks and the app's check must pass before a change merges into `main`; both
workflows run on every pull request. The app's engine tests run against
`mock-llm` with the pinned engines installed, and `IA_SH_REQUIRE_ENGINES=1`
makes a missing engine a failure rather than a skip.

- Intent and affected trust boundary.
- Tests executed and sanitized result summary.
- Artifact/dependency provenance changes.
- Migration and rollback behavior.
- Documentation/ADR updates.

Do not include secrets or sensitive logs even in private pull requests.

## Releases

Versions follow [Semantic Versioning](https://semver.org/). While v2 is in
canary, server releases are pre-releases. Pushing a `server-v*` tag (for
example `server-v2.0.0-canary.2`) runs [release.yml](.github/workflows/release.yml), which re-runs the gates,
builds the Windows binaries, and attaches them with an SBOM and `SHA256SUMS` to
a GitHub release; its notes come from `server/docs/releases/<tag>.md` when that
file exists. Move the changelog's `Unreleased` entries under the new version in
the same change that adds the notes. App releases are tagged `app-v*` with the
version in `app/apps/desktop/tauri.conf.json`: pushing the tag runs
[app-release.yml](.github/workflows/app-release.yml), which builds the NSIS
installer with `app/scripts/instalador.ps1` and the pinned `tauri-cli`, writes
`SHA256SUMS`, attests the build's provenance and opens a draft release, whose
notes come from `app/docs/releases/<tag>.md` when that file exists.
