**Local AI 1.1.0** — the desktop app for local models: chat through Llama Chat, coding agents over ACP (OpenCode, Claude Agent, Codex), a personal memory that agents read only with your consent, and the server in the tray. The interface is in Portuguese.

This is the first release under the new name and from the [Local_AI](https://github.com/Sitr3n01/Local_AI) repository; 1.0.x was IA_SH_2.

## What's new

- **The agent engines install from the app.** In **Configurações → Modelos e agentes**, **Instalar** sets up the pinned OpenCode 1.18.4 and the Claude and Codex ACP adapters (about 1.3 GB from npm; Node.js 22 required).
- **No setup reminders on the home screen.** The diagnostic lives in the settings. Agent mode asks for a working folder the first time it needs one.
- **One name, Local AI**, across the window, the tray and the server pages. Data moves from the IA_SH_2 folders on the first start.
- **`local-ai.exe`**, and an uninstaller that turns off "open with Windows" and gives the server's own startup entry back. Your conversations and memory stay.
- **Security:** the app talks to the server only over loopback; tests pin the window's content security policy.
- **Removed:** the Hermes engine, which never left its disabled state.

## Install

You need the Local AI server installed: see the [installation guide](https://github.com/Sitr3n01/Local_AI/blob/main/docs/guide/INSTALL.md) ([português](https://github.com/Sitr3n01/Local_AI/blob/main/docs/guide/INSTALL.pt-BR.md)).

1. Download `Local.AI_1.1.0_x64-setup.exe` and `SHA256SUMS` below, and check the hash.
2. Run the installer: per user, no administrator. It is not code-signed, so SmartScreen may warn; the build's provenance is attested by GitHub (`gh attestation verify '<installer>' --repo Sitr3n01/Local_AI`).

If you have IA_SH_2 1.0.x installed, uninstall it after checking that your conversations and memory appear in Local AI.

The full list of changes is in the [app changelog](https://github.com/Sitr3n01/Local_AI/blob/main/app/CHANGELOG.md) (Portuguese).
