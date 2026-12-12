# Changelog

Each part keeps its own changelog, with its own versions and tags:

- the server: [`server/CHANGELOG.md`](server/CHANGELOG.md), in English, tags `server-v*` (before the merge, `v2.0.0-canary.1`);
- the app: [`app/CHANGELOG.md`](app/CHANGELOG.md), in Portuguese, tags `app-v*` (before the merge, `v1.0.0` and `v1.0.1` in the IA_SH_2 repository, kept here as `app-v1.0.0` and `app-v1.0.1`).

This file records what changes the repository as a whole.

## 2026-12-12: the app 1.2.0 and a drawn architecture

- The app 1.2.0 ([changelog](app/CHANGELOG.md)), with the README screenshots taken again from its demo build: the cover, the chat, the agent's model menu, the server page, the tray window, the memory access history and the diagnostics.
- The architecture diagram is now an SVG in a light and a dark version, drawn by [`docs/images/architecture.py`](docs/images/architecture.py). It replaces the Mermaid chart and the text diagram in both READMEs.
- The server builds with Go 1.26.12, for three `net/http` advisories ([server changelog](server/CHANGELOG.md)).

## 2026-12-09: the launch

- Guides for someone new to the project, in English and Portuguese: [install](docs/guide/INSTALL.md) the server and the app, [use](docs/guide/USE.md) them, and [troubleshoot](docs/guide/TROUBLESHOOTING.md). The server's first installation is scripted end to end, downloads included (`Get-V2Prerequisites.ps1`).
- [docs/EVIDENCE.md](docs/EVIDENCE.md) lists every published figure with its date, its source and its raw data, now the `evidence-2026-12` release archive. The README's results lead with the current roster.
- The documentation of both parts is split into current, experimental and history, indexed in [docs/README.md](docs/README.md).
- CI: the app's engine tests run with the pinned engines installed instead of skipping; the PowerShell self-tests also run under Windows PowerShell 5.1; a link and anchor check and the binary gate cover the whole repository; `cargo-deny`; an app release workflow with build provenance. The Cargo and npm dependency advisories are fixed.
- The app 1.1.0 and the server's `2.0.0-canary.2`, each with its own changelog.

## 2026-12-09: what belongs to one machine leaves the repository

- `AGENTS.md` and `CLAUDE.md` (root, `app/`, `server/`) and `.claude/launch.json` are no longer versioned: they are instructions and settings for one workstation, and the root `.gitignore` now keeps them, editor folders, local environment files, logs and local databases out. What a contributor needs from them is in `CONTRIBUTING.md`.
- The internal working documents left the tree: hand-offs, backlogs, plans and the GPU night runbooks (`app/docs`, `server/docs/plans`), with the night scripts (`noite-fase3.ps1`, `sondas-elenco.py`, `baixar-visao.ps1`). They stay in the history.
- Scripts no longer default to one user's paths: the Codex home comes from `%USERPROFILE%`, Go and Python from `PATH`. The unused `Test-V2Zstd.ps1` and an unreferenced copy of the social preview are gone, the `.mailmap` too, and 79 scratch files under `server/benchmarks/campaign-256k/work-*`, already covered by the ignore rules, are no longer tracked.

## 2026-12-08: one repository

- `Sitr3n01/local-ai-provider` and `Sitr3n01/IA_SH_2` became one repository, Local_AI. The server moved under `server/` and the app under `app/`, each by a commit that only renames, and the app's history joined by a merge: every commit of both keeps its hash, and `git log --follow` crosses the moves.
- The root holds what both share: this file, the READMEs (English and Portuguese), `AGENTS.md`, `SECURITY.md`, `CONTRIBUTING.md`, `NOTICE`, the license and `.github` (`server-ci`, `app-ci`, CodeQL, the server release, Dependabot).
- The server's tray window is gone; the app's tray is the only one ([ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md)).
- The app is now called Local AI, and its data folders take its identifier, `app.local-ai.desktop`; the old folders move on its first start.
- Branches with commits found nowhere else were kept as tags under `archive/server/` and `archive/app/`.
