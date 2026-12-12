**Local AI 1.2.0** — a round of fixes and tidying from the first real use: the chat, the agent, the settings and the server panel.

## New

- **The agent marks models without server tools.** A model the server cannot give tools to shows as disabled, with "Ainda sem ferramentas no servidor" (still without tools on the server). Before, choosing one failed on every message. Only Gemma 4 12B QAT has tools on the server today. A model becomes available on its own once the server turns its tools on, with no app update.
- **Gemma 4 12B Uncensored in the agent,** under the same rule: it stays disabled until its tools are on. The other uncensored variant stays in the chat only.
- **Your profile reaches the chat.** The "Sobre você" text (about you) is added to the start of the Llama Chat and custom chat instructions, up to 4,000 characters, with a **Usar no chat** switch that is on by default. The agent still reads it only when you allow it, each time.
- **Permission requests stay by the composer.** Memory and tool requests show their options there, and they close with a "denied" notice when the 120-second deadline passes.
- **The settings are six pages:** Geral, Personalização, Memória, Projetos, Chat and Modelos e agentes. "Conta" moved into Personalização, where "Seu nome" is shown in the sidebar. "Preferências" is now **Geral**, which also has the theme (Claro, Escuro or Automático, which follows Windows) and **Reduzir movimento**. Old links open the new pages.
- **Ctrl+,** opens the settings. Geral has a list of keyboard shortcuts.
- **The model menu says what each model does** ("Lê imagens · até 256k") and marks the loaded one. The model choice sits in the composer in both modes.
- **The chat header shows the conversation title** in both modes. In Llama Chat, the title is the one the model gives after the first reply.
- **Both sidebars have the same layout,** with New conversation (Ctrl K), Search and the same footer. In agent mode, Search filters conversations by title.

## Changed

- **Llama Chat settings save as you type.** The "Salvar os ajustes" button is gone, and closing the dialog keeps your changes. "Pedir um título ao modelo" works.
- **Full control asks for confirmation** before it turns on.
- **The Motor submenu** shows only in agent mode. Models and agents has three parts: Diagnóstico, Agentes and Modelos.
- **"Liberar para a próxima conversa" is removed** from memory settings. It was a one-click action that sat next to the real switches.
- **Notifications queue** and last as long as their text needs.
- **Search in settings** matches the start of words, so "tema" no longer finds "sistema".
- **One icon to unload a model:** an arrow over a rounded base, in the tray ("Descarregar" now has an icon), in the server panel's eject button and in Llama Chat's model selector. "Anexar arquivos" (attach files) in Llama Chat no longer shows the glasses badge for vision models.

## Fixed

- **"Permitido" only after the app has really allowed it.** Answering a permission or memory request that had already timed out now says so, instead of showing "Permitido" while the agent was denied.
- **In the tray, the app rests.** With the window closed to the tray, the page is hidden too, so it stops polling the server and Windows can throttle it.
- **Ctrl+, inside Llama Chat** opens the app's settings, not Llama Chat's own dialog.
- **"Tentar de novo"** (try again) when Llama Chat does not answer, next to the custom interface.
- **On a fresh install, Enter sends in Llama Chat.** Before, Enter could add a new line instead of sending until a setting was changed.
- **A photo in the chat no longer counts as 1.4 million tokens.** The image is reduced before it is sent (longest side up to 1536 px). How the server counts images depends on its own update.
- **The Llama Chat settings:** the mouse wheel scrolls the dialog over them, a checked option looks checked, and the token count under a reply shows only the number. The reply buttons have no shadow halo.
- **Menus** grow to fit the Portuguese text.
- **The server panel and page are in Portuguese,** without "context", "Runtime", "commit" or "edge". The idle panel says the chosen model loads on the first request. The page warns when its numbers are out of date.
- **The tray** no longer stays on "Conectando" when the server does not answer. It offers **Tentar de novo** and **Iniciar o servidor**.
- **Esc** with the server drawer open no longer stops a reply.
- **Chat errors** appear as one line in the message when a reply stops halfway, without a repeated warning.
- **The custom chat interface** accepts drag and drop for attachments, with a size limit and one notice for the refused files.
- **Recentes** no longer misses conversations when you use Llama Chat a lot: its copies are left out before the list is cut.
- **A permission or memory request while the window is in the tray** now shows the window, without taking focus from the program you are in, and flashes it in the taskbar. Before, the request stayed invisible until it timed out and was denied.
- **The Motor submenu marks engines that are not installed** ("não instalado · veja Modelos e agentes").
- **With no model that has tools,** the agent says so before sending, instead of picking a model that cannot run.
- **With no models at all,** the model menu says why ("Servidor desligado") instead of opening empty.
- **Quitting** no longer waits on a stuck agent session (10 seconds at most), and a second launch no longer touches the first one's databases.
- **Network errors** are short Portuguese sentences instead of the library's raw English text.
- **The tray** follows **Reduzir movimento** and says "teste" or "estável" instead of "canary" or "final".

## Install

1. Download `Local.AI_1.2.0_x64-setup.exe` and `SHA256SUMS` below, and check the hash.
2. Run the installer: per user, no administrator. It installs over 1.1.x and keeps your conversations, memory and settings. The installer now includes the license texts of Llama Chat (llama.cpp) and Marked, in the `licencas` folder. It is not code-signed, so SmartScreen may warn; the build's provenance is attested by GitHub (`gh attestation verify '<installer>' --repo Sitr3n01/Local_AI`).

The full list of changes is in the [app changelog](https://github.com/Sitr3n01/Local_AI/blob/main/app/CHANGELOG.md) (Portuguese).
