**Local AI 1.1.2** — fixes from the first real use, plus two small additions.

## Fixed

- **The chat scrolls again.** A conversation longer than the window was cut off and could not be scrolled; Llama Chat's own scroll-to-bottom shifted the sidebar and the message box. The page now scrolls, with the sidebar pinned at the top and the box at the bottom.
- **The chat no longer switches to the custom interface by itself:**
  - While Llama Chat loads, the window says "Abrindo o chat…" (opening the chat).
  - If it does not answer in 10 seconds, it reloads once. After that, the window offers **Usar a interface personalizada** (use the custom interface) instead of switching on its own.
  - Going back to the chat (the Back button, the tray, deleting a conversation) brings Llama Chat back.
- **The token, time and speed badges** no longer copy their text when clicked, and use one number format ("7,0 s", "65,05 tokens/s").
- **Web search (Exa) is off by default.** Turn it on in **Configurações → Chat**. If 1.1.0 or 1.1.1 turned it on without you choosing it, it is turned off once.

## New

- **An eject button in the server panel** takes the loaded model out of memory. It is the same action as in the tray, and it waits while a request is running.
- **The theme button in Llama Chat's sidebar**, next to **Configurações**, switches the whole app between light and dark.

## Install

1. Download `Local.AI_1.1.2_x64-setup.exe` and `SHA256SUMS` below, and check the hash.
2. Run the installer: per user, no administrator. It installs over 1.1.x and keeps your conversations, memory and settings. It is not code-signed, so SmartScreen may warn; the build's provenance is attested by GitHub (`gh attestation verify '<installer>' --repo Sitr3n01/Local_AI`).

The full list of changes is in the [app changelog](https://github.com/Sitr3n01/Local_AI/blob/main/app/CHANGELOG.md) (Portuguese).
