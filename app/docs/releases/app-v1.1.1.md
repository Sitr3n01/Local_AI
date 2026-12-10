**Local AI 1.1.1** — the agent engines updated.

## What's new

- **New pinned engines:** OpenCode 1.19.6 (was 1.18.4), the Claude ACP adapter 0.115.0 (was 0.113.0, with the Agent SDK 0.3.333) and the Codex ACP adapter 2.13.0 (was 2.12.1; Codex stays at 0.172.0).
- **Updating from 1.1.0:** **Configurações → Modelos e agentes** shows the engines as "em outra versão" (another version); **Instalar** replaces the three with the new ones (about 1.3 GB from npm; Node.js 22 required).
- **The diagnostic now checks the OpenCode in the app's folder against the pinned version,** as it does for the adapters, so an OpenCode-only update is noticed too. An OpenCode from elsewhere (`IA_SH_OPENCODE` or `PATH`) still counts as it is.

## Install

You need the Local AI server installed: see the [installation guide](https://github.com/Sitr3n01/Local_AI/blob/main/docs/guide/INSTALL.md) ([português](https://github.com/Sitr3n01/Local_AI/blob/main/docs/guide/INSTALL.pt-BR.md)).

1. Download `Local.AI_1.1.1_x64-setup.exe` and `SHA256SUMS` below, and check the hash.
2. Run the installer: per user, no administrator. It installs over 1.1.0 and keeps your conversations, memory and settings. It is not code-signed, so SmartScreen may warn; the build's provenance is attested by GitHub (`gh attestation verify '<installer>' --repo Sitr3n01/Local_AI`).

The full list of changes is in the [app changelog](https://github.com/Sitr3n01/Local_AI/blob/main/app/CHANGELOG.md) (Portuguese).
