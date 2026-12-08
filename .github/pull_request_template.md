## Intent

<!-- What changes and why. Link the issue or ADR when there is one. -->

## Trust boundary

<!-- The boundary this touches — listeners, credentials, the administrative surface, logging, artifacts — or "none". -->

## Evidence

- [ ] Server (`server/`): `go test ./...` and `go vet ./...` pass, and `gofmt -l .` lists nothing
- [ ] Server: monitor lint and DOM tests pass (when `internal/monitor/web/` or `frontend/` changed)
- [ ] Server: `scripts/v2/Test-V2Manifest.ps1` passes (when `config/` changed)
- [ ] App (`app/`): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass

<!-- Sanitized result summary: counts, timings, hashes. No prompts, responses, or credentials. -->

## Provenance

<!-- New or changed dependencies, runtimes, or model artifacts, with pinned versions and SHA-256. Write "none" otherwise. -->

## Migration and rollback

<!-- How a deployed canary moves to this change, and back. -->

## Documentation

- [ ] The changelog of the part that changed (`server/CHANGELOG.md` or `app/CHANGELOG.md`) updated
- [ ] ADR added or amended (trust boundary, public API, autonomy rule, deployment mechanism, or compatibility promise)
- [ ] README or docs updated
