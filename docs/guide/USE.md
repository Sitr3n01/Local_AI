# Use Local AI

*[Português](USE.pt-BR.md)*

The app's interface is in Portuguese; this guide names each control as it appears on screen, with a translation.

## Chat and Agent

The selector at the top left switches between **Chat** and **Agente** (agent). They never run at the same time: the server has one GPU and one inference slot, so a request waits in a first-come queue while another one runs, and the status line under the answer says so (**Na fila**, queued).

### Chat

The chat is Llama Chat, the web interface of `llama-server`, inside the app. Choose the model in the menu next to the message box; the default is Gemma 4 12B QAT.

- **Photos and videos:** the **+** to the left of the box attaches them, for a model that reads images (Gemma 4 12B QAT and both Qwen 4 files). The app shrinks a photo and takes up to eight frames from a video.
- **Reasoning effort:** in the model menu, for the models that think.
- **Web search** goes through Exa. It is off until you turn it on in **Configurações → Chat**; it works only with a model that uses tools.
- **Personalization:** what you write in **Configurações → Personalização** (your name, what you do, how you like answers and other facts) goes at the start of every chat conversation, before Llama Chat's system message, and only to the local model. The **Usar no chat** (use in chat) switch on the same page turns it off.
- **Theme:** in **Configurações → Geral** (general): light, dark or automatic (follows Windows). The moon or sun button at the bottom of the sidebar switches directly between light and dark.

### Agent

An agent works in a folder of your computer with one of three engines: **OpenCode**, **Claude Agent** or **Codex**, chosen in the model menu under **Motor**. They are installed from **Configurações → Modelos e agentes** (see [Install](INSTALL.md#the-app)).

- **Where it works:** the first button under the message box. A conversation inside a project works in the project's folder; outside a project, in the default folder. The first time there is none, the app asks.
- **What it may do:** the next button sets the permissions for the conversation:
  - **Perguntar** (ask, the default): it asks before editing a file or running a command;
  - **Aceitar edições** (accept edits): it edits the folder's files without asking, and still asks for commands;
  - **Planejar** (plan): it only reads and proposes;
  - **Controle total** (full control): it edits and runs commands without asking, also outside the folder and with internet access, and it can read your memory without asking. Use it only on a folder you would let anyone change.

  If an engine cannot honour the chosen mode, the run fails instead of continuing with more freedom.
- **Permission requests** appear above the message box: **Permitir uma vez** (allow once), **Permitir nesta sessão** (allow for this session) or **Negar** (deny).
- **Memory requests:** when the agent wants to read your profile, your projects or your memories, the request appears in the same place, with the reason: **Permitir nesta sessão** or **Negar**, and **Ver o que está salvo** (see what is saved) to check first. With no answer in 2 minutes, the request is denied and leaves the screen.

## Memory and projects

- **Personalization and memory:** what you tell the app about yourself (**Configurações → Personalização**), saved memories (**Configurações → Memória**) and project descriptions live in a local database.
  - **In the chat:** only the personalization goes in, while **Usar no chat** is on.
  - **In the agent:** nothing goes in by itself. The agent asks for each read in the conversation and reads only with your permission (except in **Controle total**). Every read is recorded in **Histórico de acesso** (access history), in **Configurações → Memória**. A timeout, an error or a wrong token counts as a refusal.
- **Projects:** a project is a folder of your computer (**Novo projeto** opens the folder picker). Conversations born in a project appear under it in the sidebar; **Recentes** has the ones outside any project. **Buscar** (search), at the top of the sidebar, filters conversations by title.

## Models and context

| Model | Use it for |
|---|---|
| **Gemma 4 12B QAT** (default) | Chat and agent; images; up to 256k of context, 512k as an experimental tier |
| **Qwen 4 35B-A3B UD-IQ3_XXS** | Long context with better quality, up to 512k; images |
| **Qwen 4 35B-A3B UD-IQ1_M** | Long context, faster; the only 1M tier (experimental) |
| **gpt-oss 20B** | An alternative with reasoning, up to 256k (experimental) |

The server picks the smallest **context tier** that fits the conversation and moves up as it grows; the ring next to the model shows how full the window is. A long reading takes time: hundreds of thousands of tokens can take many minutes, and the status line shows **Lendo o contexto** (reading the context) with the elapsed time. Esc cancels.

If a tier does not fit in the memory free right now, the server refuses it instead of slowing the whole computer down: the answer shows **Não cabe agora** (does not fit right now), the server's numbers, and a button to retry with a tier that fits.

## The tray and the server panel

- **The tray icon** opens a small window with the server: the loaded model, memory use, load, switch or unload a model, start or stop the server. Closing the main window keeps the app in the tray; **Sair** (quit) in the icon's menu closes it.
- **The server panel** (the button at the top right) shows the model, speed, context, GPU, VRAM, RAM, temperature and power, with a full page for the details. The eject button at its top takes the loaded model out of memory; it waits while a request is running.

## Other clients

The server speaks the OpenAI and Anthropic APIs on `http://127.0.0.1:18090`, so Codex, OpenCode, Claude Desktop and other harnesses can use it directly with their own keys. The [server README](../../server/README.md) and [Claude Desktop](../../server/docs/CLAUDE_DESKTOP.md) explain how.

If something goes wrong: [Troubleshooting](TROUBLESHOOTING.md).
