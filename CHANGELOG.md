# Changelog

Each part keeps its own changelog, with its own versions and tags:

- the server: [`server/CHANGELOG.md`](server/CHANGELOG.md), in English, tags `server-v*` (before the merge, `v2.0.0-canary.1`);
- the app: [`app/CHANGELOG.md`](app/CHANGELOG.md), in Portuguese, tags `app-v*` (before the merge, `v1.0.0` and `v1.0.1` in the IA_SH_2 repository, kept here as `app-v1.0.0` and `app-v1.0.1`).

This file records what changes the repository as a whole.

## 2026-12-08: one repository

- `Sitr3n01/local-ai-provider` and `Sitr3n01/IA_SH_2` became one repository, Local_AI. The server moved under `server/` and the app under `app/`, each by a commit that only renames, and the app's history joined by a merge: every commit of both keeps its hash, and `git log --follow` crosses the moves.
- The root holds what both share: this file, the READMEs (English and Portuguese), `AGENTS.md`, `SECURITY.md`, `CONTRIBUTING.md`, `NOTICE`, the license and `.github` (`server-ci`, `app-ci`, CodeQL, the server release, Dependabot).
- The server's tray window is gone; the app's tray is the only one ([ADR 0030](server/docs/adr/0030-the-desktop-app-is-the-only-tray.md)).
- The app is now called Local AI, and its data folders take its identifier, `app.local-ai.desktop`; the old folders move on its first start.
- Branches with commits found nowhere else were kept as tags under `archive/server/` and `archive/app/`.
