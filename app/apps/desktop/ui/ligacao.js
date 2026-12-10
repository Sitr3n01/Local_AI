"use strict";
/* Liga a interface do protótipo ao Api (api.js). Carregado depois de painel.js e configuracoes.js. */
const engineIds = { OpenCode: "opencode", "Claude Agent": "claude", Codex: "codex" };
const modelsByName = new Map();
const modelOptionTemplate = document.querySelector("#model-menu [data-model-option]").cloneNode(true);
let allModels = [];
let modelsLoaded = false;
let savedSettings = null;
let activeRun = null;
let pendingPermissionId = null;
// O modo de permissão do agente: ask, edits, plan ou full (pasta.js mostra e troca; o padrão é perguntar)
let agentPermissionMode = "ask";
let lastQueuePosition = null;
let serverWasOnline = null;

function failure(error) { toast(typeof error === "string" ? error : (error && error.message) || "Algo deu errado."); }
const inAgentMode = () => mode === "Agente";

/* ---- Configurações ---- */
function selectedModel() { return modelsByName.get(document.querySelector("#model-select").value) || null; }
function currentSettings() {
  const picked = selectedModel();
  const base = savedSettings || { model: "", agentModel: "" };
  return {
    nickname: currentNickname,
    fullName: (savedSettings && savedSettings.fullName) || "", // sem campo na interface: mantém o gravado
    sendShortcut: document.querySelector("#send-shortcut").value,
    reduceMotion: document.querySelector("#reduce-motion").checked,
    model: !inAgentMode() && picked ? picked.id : base.model,
    agentModel: inAgentMode() && picked ? picked.id : base.agentModel,
    engine: engineIds[document.querySelector("#engine-select").value] || "opencode",
    effort,
    experimentalEffort: document.querySelector("#experimental-effort").checked,
    agentWorkdir: document.querySelector("#agent-workdir").value.trim(),
    claudeLoadUserConfig: document.querySelector("#claude-user-config").checked,
    startServer: document.querySelector("#start-server").checked,
    personalizeChat: document.querySelector("#personalize-chat").checked,
    agentPermissionMode
  };
}
/** Grava as configurações; a promessa diz se deu certo. */
function saveSettings() {
  return Api.settingsSave(currentSettings()).then(saved => {
    savedSettings = saved;
    document.dispatchEvent(new CustomEvent("ia:settings"));
    return true;
  }).catch(error => {
    failure(error);
    if (savedSettings) applySettings(savedSettings); // volta ao que está gravado
    return false;
  });
}
function applySettings(s) {
  savedSettings = s;
  currentNickname = s.nickname || "Usuário";
  renderProfile();
  document.querySelector("#send-shortcut").value = s.sendShortcut;
  document.querySelector("#reduce-motion").checked = s.reduceMotion;
  app.dataset.reduceMotion = String(s.reduceMotion);
  const workdir = document.querySelector("#agent-workdir");
  workdir.value = s.agentWorkdir || "";
  document.dispatchEvent(new CustomEvent("ia:workspace")); // o botão da pasta (pasta.js) mostra a padrão
  document.querySelector("#claude-user-config").checked = s.claudeLoadUserConfig !== false;
  document.querySelector("#start-server").checked = s.startServer !== false;
  document.querySelector("#personalize-chat").checked = s.personalizeChat !== false;
  agentPermissionMode = s.agentPermissionMode || "ask";
  document.dispatchEvent(new CustomEvent("ia:permission-mode"));
  const engineSelect = document.querySelector("#engine-select");
  const engine = Object.keys(engineIds).find(name => engineIds[name] === s.engine);
  if (engine) engineSelect.value = engine;
  effort = s.effort; // legado: a interface usa o esforço do perfil de cada modelo
  document.querySelector("#experimental-effort").checked = Boolean(s.experimentalEffort);
  renderModels();
  document.dispatchEvent(new CustomEvent("ia:settings"));
}

/* ---- Modelos: o chat lista os de chat, o agente os de agente ---- */
function modelsForMode() {
  return allModels.filter(model => inAgentMode() ? model.role !== "chat" : model.role !== "agent");
}
/** O agente só roda com um modelo que o servidor deixa usar ferramentas: sem elas, ele recusa os
 *  pedidos dos motores. O modelo fica no menu, desativado e com o motivo, até o servidor ligar. */
function usableNow(model) {
  return !inAgentMode() || model.tools !== false;
}
/** A linha sob o nome do modelo, só com dados: "Lê imagens · até 256k". Vazia se não houver nada. */
function modelNote(model) {
  const parts = [];
  if (model.vision) parts.push("Lê imagens");
  const profile = model.profile;
  if (profile && profile.autoCeiling && Array.isArray(profile.tiers)) parts.push("até " + tierLabel(profile, profile.autoCeiling));
  return parts.join(" · ");
}
/** A marca "Carregado" fica no modelo que está na memória do servidor (servidor.js sabe qual é). */
function markLoadedModel() {
  const id = window.ServerView ? window.ServerView.loadedModelId() : null;
  document.querySelectorAll("#model-menu [data-model-option]").forEach(option => {
    const model = modelsByName.get(option.dataset.modelOption);
    const tag = option.querySelector(".model-loaded-tag");
    const wanted = Boolean(id && model && model.id === id);
    if (wanted && !tag) {
      const chip = document.createElement("span"); chip.className = "option-tag model-loaded-tag"; chip.textContent = "Carregado";
      option.firstElementChild.firstChild.after(" ", chip);
    } else if (!wanted && tag) {
      if (tag.previousSibling && tag.previousSibling.nodeType === Node.TEXT_NODE && tag.previousSibling.textContent === " ") tag.previousSibling.remove();
      tag.remove();
    }
  });
}
document.addEventListener("ia:server", markLoadedModel);
// com o painel do servidor fechado não há leitura em andamento: ao abrir o menu, lê uma vez
document.querySelector("#model-menu").addEventListener("toggle", event => {
  if (event.newState === "open" && window.ServerView) window.ServerView.refresh();
});
function renderModels(models) {
  if (models) allModels = models;
  const visible = modelsForMode();
  modelsByName.clear(); visible.forEach(model => modelsByName.set(model.name, model));
  const select = document.querySelector("#model-select");
  // "Servidor desligado" só quando o árbitro diz que está desligado; a lista pode faltar por outro motivo
  // no modo agente, sem nenhum modelo com ferramentas, nenhum fica escolhido: o envio recusa antes de mandar
  const noTools = visible.length > 0 && !visible.some(usableNow);
  const placeholder = noTools ? "Nenhum modelo com ferramentas" : allModels.length ? "Nenhum modelo para este modo" : serverWasOnline === false ? "Servidor desligado" : "Sem modelos disponíveis";
  select.replaceChildren(...(visible.length && !noTools ? visible.map(model => new Option(model.name, model.name)) : [new Option(placeholder, placeholder)]));
  const menu = document.querySelector("#model-menu");
  menu.querySelectorAll("[data-model-option], [data-model-empty]").forEach(option => option.remove());
  const anchor = menu.querySelector("#model-context");
  if (!visible.length) {
    // o menu não fica uma caixa vazia: a mesma frase do botão, sem foco
    const empty = document.createElement("div");
    empty.className = "composer-menu__heading"; empty.setAttribute("role", "presentation"); empty.dataset.modelEmpty = "";
    empty.textContent = placeholder;
    menu.insertBefore(empty, anchor);
  }
  visible.forEach(model => {
    const option = modelOptionTemplate.cloneNode(true);
    option.dataset.modelOption = model.name;
    option.firstElementChild.firstChild.textContent = model.name;
    const usable = usableNow(model);
    const note = usable ? modelNote(model) : "Ainda sem ferramentas no servidor";
    if (note) { const small = document.createElement("small"); small.textContent = note; option.firstElementChild.append(small); }
    if (!usable) {
      option.setAttribute("aria-disabled", "true");
      option.title = "O servidor ainda não liberou as ferramentas deste modelo, e sem elas o agente não roda.";
    }
    option.addEventListener("click", () => {
      if (!usable) return;
      select.value = model.name; syncEnvironment(); saveSettings(); closeComposerMenu("#model-menu");
    });
    menu.insertBefore(option, anchor);
  });
  const wanted = savedSettings && (inAgentMode() ? savedSettings.agentModel : savedSettings.model);
  const pick = visible.find(model => model.id === wanted && usableNow(model)) || visible.find(usableNow);
  if (pick) select.value = pick.name;
  syncEnvironment();
  markLoadedModel();
}
let lastModelsError = null; // a falha já mostrada: a nova tentativa, a cada 3 s, só avisa quando a mensagem muda
function loadModels() {
  return Api.modelsList().then(models => { modelsLoaded = true; lastModelsError = null; renderModels(models); }).catch(error => {
    modelsLoaded = false;
    if (!allModels.length) renderModels([]);
    const message = typeof error === "string" ? error : (error && error.message) || "Algo deu errado.";
    if (message !== lastModelsError) { lastModelsError = message; failure(error); }
  });
}
// o modo mudou (setMode, em painel.js): a lista de modelos é a do novo modo
document.addEventListener("ia:mode", () => renderModels());

/* ---- Estado dos modos e do servidor (árbitro) ---- */
let lastModeState = null;
/** "Na fila: posição N." sai por um caminho só, e só quando a posição muda. */
function noteQueuePosition(position) {
  if (position != null && position !== lastQueuePosition) toast("Na fila: posição " + position + ".");
  lastQueuePosition = position == null ? null : position;
}
/** O envio segue (a rodada espera na fila), mas o motivo de o modo estar indisponível aparece. */
function noteModeUnavailable(agent) {
  const state = lastModeState;
  if (state && !(agent ? state.agentAvailable : state.chatAvailable) && state.reason) toast(state.reason);
}
function applyModeState(state) {
  lastModeState = state;
  noteReloading(state.reloading || null);
  noteQueuePosition(state.queuePosition);

  const pill = document.querySelector("#server-pill");
  const busy = state.serverOnline && !state.chatAvailable && !state.agentAvailable;
  pill.hidden = state.serverOnline && !busy;
  document.querySelector("#server-pill-text").textContent = state.serverOnline ? "Servidor ocupado" : "Servidor desligado";
  pill.title = state.reason || "";
  if (state.serverOnline && (!modelsLoaded || serverWasOnline === false)) loadModels();
  const changed = serverWasOnline !== state.serverOnline;
  serverWasOnline = state.serverOnline;
  if (changed && !allModels.length) renderModels(); // só o texto de "sem modelos" depende disso
}
function pollModeState() { Api.modeState().then(applyModeState).catch(() => {}); }

/* ---- Envio, stream e cancelamento ---- */
function setRunning(running) {
  // Parar ocupa o lugar de Enviar enquanto há resposta, para a barra do compositor não quebrar linha.
  document.querySelectorAll(".pg-composer__stop").forEach(button => { button.hidden = !running; });
  document.querySelectorAll(".pg-composer__send").forEach(button => { button.hidden = running; });
  // a barra lateral marca a conversa que está respondendo (conversas.js)
  document.dispatchEvent(new CustomEvent("ia:run"));
}
function stopRun() { if (activeRun) Api.chatCancel(activeRun.id).catch(failure); }
document.querySelectorAll(".pg-composer__stop").forEach(button => button.addEventListener("click", stopRun));

/* O histórico das conversas fica no backend (conversas.db): a interface só manda a mensagem nova. */
/* projectId: o projeto em que a conversa nasce (só na primeira mensagem). */
/* context e retry: o "Tentar com 512k" de uma recusa (só nesta rodada, sem gravar a mensagem de novo). */
/* attachments: fotos e vídeos do chat (anexos.js), já reduzidos; a repetição os manda de novo. */
function startRun({ mode, route, conversationId, text, target, projectId = null, context = null, retry = false, attachments = [] }) {
  const model = selectedModel();
  const run = { id: Api.newRunId(), target, fresh: true, mode, route, conversationId, text, attachments, answer: "", reasoning: null };
  if (!model) {
    // o texto na própria resposta é o aviso: sem toast repetido
    target.textContent = mode === "agent" && modelsByName.size
      ? "Nenhum modelo com ferramentas no servidor. O agente só roda com um modelo que as use."
      : "Nenhum modelo disponível. Verifique se o servidor local está rodando: ele inicia pelo ícone do Local AI na bandeja do Windows, perto do relógio.";
    refreshConversations(); return;
  }
  activeRun = run; setRunning(true);
  run.target.dataset.waiting = "true"; // três pontos até chegar texto, raciocínio ou ferramenta
  if (mode === "agent") {
    document.querySelector(".activity-stack").replaceChildren();
    hidePermission(); hideMemoryRequests();
  }
  const req = {
    runId: run.id, mode, conversationId, text, attachments, model: model.id, projectId, context, retry,
    permissionMode: mode === "agent" ? agentPermissionMode : null,
    engine: mode === "agent" ? (engineIds[document.querySelector("#engine-select").value] || "opencode") : null
  };
  Api.chatSend(req, event => handleChatEvent(run, event)).catch(error => {
    if (!run.errored) showRunError(run, typeof error === "string" ? error : (error && error.message) || "Algo deu errado.");
  }).finally(() => {
    delete run.target.dataset.waiting; hideRunStatus(run);
    // a rodada acabou: um pedido sem resposta não vale mais
    if (run.mode === "agent") { hidePermission(); hideMemoryRequests(); }
    if (activeRun === run) { activeRun = null; setRunning(false); }
    pollModeState();
    refreshConversations();
  });
}
function clearPlaceholder(run) { if (run.fresh) { run.target.textContent = ""; run.fresh = false; } }
/* ---- Linha de estado: o que o servidor faz enquanto a resposta não mostra nada novo ---- */
const statusClients = { "claude-local": "o Claude Local", "claude-desktop": "o Claude Desktop", eigent: "o Eigent",
  opencode: "o OpenCode", codex: "o Codex", "openai-python": "um programa em Python" };
function statusDuration(seconds) {
  if (seconds < 60) return seconds + " s";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return minutes + " min" + (seconds % 60 ? " " + (seconds % 60) + " s" : "");
  return Math.floor(minutes / 60) + " h " + (minutes % 60) + " min";
}
function statusText(event) {
  const tokens = Number.isFinite(event.tokens) ? event.tokens.toLocaleString("pt-BR") + " tokens" : null;
  const parts = {
    loading: ["Carregando o modelo", Number.isFinite(event.progress) ? Math.round(event.progress * 100) + "%" : null],
    reading: ["Lendo o contexto"],
    thinking: ["Pensando", tokens],
    waiting: ["Na fila: o servidor atende " + (statusClients[event.client] || "outro programa")]
  }[event.phase];
  if (!parts) return null;
  if (event.seconds >= 3) parts.push(statusDuration(event.seconds));
  return parts.filter(Boolean).join(" · ");
}
function showRunStatus(run, event) {
  const text = statusText(event);
  if (!text) { hideRunStatus(run); if (run.fresh) run.target.dataset.waiting = "true"; return; }
  if (!run.status) {
    const line = document.createElement("p"); line.className = "run-status"; line.setAttribute("role", "status");
    const label = document.createElement("span"); const hint = document.createElement("span"); hint.className = "run-status__hint";
    line.append(label, hint); run.target.after(line); run.status = { line, label, hint };
  }
  run.status.label.textContent = text;
  // uma espera longa lembra como parar
  run.status.hint.textContent = event.seconds >= 30 ? "Esc interrompe" : "";
  run.status.line.hidden = false;
  delete run.target.dataset.waiting; // a linha substitui os três pontos
  keepScrolledDown();
}
function hideRunStatus(run) { if (run.status) run.status.line.hidden = true; }
/* ---- "Não cabe agora": a recusa do edge na própria resposta, com o texto como veio ---- */
function showRefusal(run, event) {
  clearPlaceholder(run);
  const message = run.target.closest(".pg-msg");
  message.classList.add("pg-msg--refusal");
  AgentAnswer.literal(run.target, "Não cabe agora.");
  run.target.classList.add("refusal__title");
  const text = document.createElement("p"); text.className = "refusal__text"; text.textContent = event.message;
  const actions = document.createElement("div"); actions.className = "refusal__actions";
  if (event.refusal.fits) {
    const retry = document.createElement("button"); retry.type = "button"; retry.className = "pg-btn pg-btn--filled";
    retry.textContent = "Tentar com " + tierDisplay(event.refusal.fits);
    retry.addEventListener("click", () => {
      if (activeRun) { toast("Espere a resposta terminar ou clique em Parar."); return; }
      text.remove(); actions.remove(); message.classList.remove("pg-msg--refusal");
      run.target.classList.remove("refusal__title"); AgentAnswer.literal(run.target, "");
      startRun({ mode: run.mode, route: run.route, conversationId: run.conversationId, text: run.text, target: run.target,
        context: event.refusal.fits, retry: true, attachments: run.attachments });
    });
    actions.append(retry);
  }
  const panel = document.createElement("button"); panel.type = "button"; panel.className = "pg-btn";
  panel.textContent = "Abrir o painel do servidor";
  panel.addEventListener("click", () => document.querySelector("#open-server").click());
  actions.append(panel);
  run.target.after(text, actions);
  keepScrolledDown();
}
function keepScrolledDown() {
  const area = document.querySelector("#scroll-area");
  if (area.scrollHeight - area.scrollTop - area.clientHeight < 160) area.scrollTop = area.scrollHeight;
}
function appendReasoning(run, text) {
  if (!run.reasoning) {
    const details = document.createElement("details"); details.className = "reasoning";
    const summary = document.createElement("summary"); summary.textContent = "Raciocínio";
    const body = document.createElement("p"); details.append(summary, body);
    run.target.before(details); run.reasoning = body;
  }
  run.reasoning.textContent += text;
}
const toolStates = {
  pending: ["waiting", "#i-clock", "Aguardando"], running: ["running", "#i-clock", "Em execução"],
  complete: ["complete", "#i-check", "Concluído"], failed: ["failed", "#i-close", "Falhou"]
};
function icon(href, className) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "pg-icon" + (className ? " " + className : "")); svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use"); use.setAttribute("href", href);
  svg.append(use); return svg;
}
function renderTool(event) {
  const stack = document.querySelector(".activity-stack");
  let item = [...stack.children].find(el => el.dataset.toolId === event.id);
  if (!item) {
    item = document.createElement("details"); item.className = "pg-tool"; item.dataset.toolId = event.id;
    item.dataset.empty = "true"; // sem detalhe, o cartão não abre (e não mostra a seta)
    const head = document.createElement("summary"); head.className = "pg-tool__head"; head.tabIndex = -1;
    head.addEventListener("click", click => { if (item.dataset.empty === "true") click.preventDefault(); });
    const title = document.createElement("span"); title.className = "pg-tool__title";
    const status = document.createElement("span"); status.className = "pg-tool__status";
    const body = document.createElement("div"); body.className = "pg-tool__body pg-mono";
    head.append(icon("#i-code"), title, status, icon("#i-chevron", "pg-tool__chevron"));
    item.append(head, body); stack.append(item);
  }
  const head = item.firstElementChild;
  if (event.title) head.querySelector(".pg-tool__title").textContent = event.title;
  else if (!head.querySelector(".pg-tool__title").textContent) head.querySelector(".pg-tool__title").textContent = event.kind || "Ferramenta";
  const state = toolStates[event.status];
  if (state) {
    const status = head.querySelector(".pg-tool__status");
    status.dataset.state = state[0];
    status.replaceChildren(icon(state[1]), state[2]);
  }
  if (event.detail) {
    item.querySelector(".pg-tool__body").textContent = event.detail;
    delete item.dataset.empty; head.removeAttribute("tabindex");
  }
}
function handleChatEvent(run, event) {
  noteRunMetrics(run, event); // velocidade e anel de contexto (servidor.js)
  if (!["queued", "started", "context", "usage", "metrics", "notice", "status"].includes(event.type)) delete run.target.dataset.waiting;
  switch (event.type) {
    case "queued": noteQueuePosition(event.position); break;
    case "started": clearPlaceholder(run); break;
    case "delta":
      clearPlaceholder(run); clearContextGrowing();
      run.answer += event.text;
      AgentAnswer.stream(run.target, run.answer); // Markdown no chat e no agente
      break;
    case "reasoning": appendReasoning(run, event.text); keepScrolledDown(); break;
    case "status": showRunStatus(run, event); break;
    case "tool": renderTool(event); keepScrolledDown(); break;
    case "usage": run.usage = event; break;
    case "notice": toast(event.message); break;
    case "context": noteContextEvent(event); break;
    case "permissionRequest": showPermission(event); break;
    case "memoryGrantRequest": showMemoryRequest(event); break;
    case "done":
      clearContextGrowing(); hideRunStatus(run);
      if (event.reason === "cancelled") toast("Resposta interrompida.");
      break;
    case "error":
      clearContextGrowing(); hideRunStatus(run);
      run.errored = true;
      if (event.refusal) { showRefusal(run, event); break; }
      showRunError(run, event.message, event.retract);
      break;
  }
}
/** O erro aparece na própria mensagem: sem resposta ainda, no lugar dela; depois de uma resposta
 *  parcial, numa linha apagada embaixo dela. O aviso só entra quando a conversa não está à vista.
 *  retract: o texto mostrado era o próprio erro (o Codex devolve o erro do servidor como resposta). */
function showRunError(run, message, retract = false) {
  run.errored = true;
  if (run.fresh || retract) {
    clearPlaceholder(run);
    AgentAnswer.literal(run.target, message);
  } else {
    const line = document.createElement("p"); line.className = "message-error"; line.setAttribute("role", "alert");
    line.textContent = "A resposta parou: " + message;
    run.target.after(line);
    keepScrolledDown();
  }
  if (!run.target.isConnected || run.route !== activeRoute) toast(message);
}
/* Esc faz uma coisa só: fecha o que está por cima. Gaveta do painel do servidor, gaveta da barra lateral,
   menus e caixas de diálogo vêm antes; sem nada por cima, interrompe a resposta. */
document.addEventListener("keydown", event => {
  if (event.key !== "Escape" || !activeRun || dialog.open || document.querySelector(":popover-open")) return;
  const serverDrawer = document.querySelector("#server-scrim");
  if ((serverDrawer && !serverDrawer.hidden) || app.classList.contains("nav-open")) return;
  stopRun();
});

/* ---- Pedidos do agente: dois painéis presos ao compositor, que continuam o contorno da caixa de texto ----
   Cada pedido tem prazo (timeoutSecs): ao vencer, o backend já negou, então ele sai da tela e nada mais é respondido. */
const EXPIRED_TOAST = "Sem resposta a tempo: o pedido foi negado.";
const DEFAULT_REQUEST_SECS = 120;
function expireAfter(request, onExpire) {
  const seconds = Number.isFinite(request.timeoutSecs) && request.timeoutSecs > 0 ? request.timeoutSecs : DEFAULT_REQUEST_SECS;
  return setTimeout(onExpire, seconds * 1000);
}
/** O pedido mudou a tela do agente: volta para ela se o usuário foi para outra. */
function revealRun() { if (activeRun && activeRun.route !== activeRoute) navigate(activeRun.route); }
/** Foca o botão principal do pedido, sem roubar o foco de quem está escrevendo uma instrução. */
function focusRequest(button) {
  if (!document.activeElement || !document.activeElement.matches("textarea, input")) button.focus();
}

/* Permissão de uma ferramenta */
const permissionDock = document.querySelector("#permission-section");
let permissionTimer = null;
function showPermission(request) {
  clearTimeout(permissionTimer);
  pendingPermissionId = request.id;
  revealRun();
  document.querySelector("#permission-title").textContent = request.title;
  document.querySelector("#permission-who").textContent = request.who;
  document.querySelector("#permission-what").textContent = request.command;
  const description = document.querySelector("#permission-description");
  description.textContent = request.description || "";
  description.hidden = !request.description;
  permissionDock.hidden = false;
  focusRequest(permissionDock.querySelector('[data-permission="once"]'));
  permissionTimer = expireAfter(request, () => { hidePermission(); toast(EXPIRED_TOAST); });
  keepScrolledDown();
}
function hidePermission() {
  clearTimeout(permissionTimer);
  pendingPermissionId = null;
  const hadFocus = permissionDock.contains(document.activeElement);
  permissionDock.hidden = true;
  if (hadFocus) threadInput.focus();
}
permissionDock.querySelectorAll("[data-permission]").forEach(el => el.addEventListener("click", () => {
  const decision = el.dataset.permission;
  const id = pendingPermissionId;
  hidePermission(); // some já: um segundo clique não manda outra resposta
  if (!id) return;
  // o aviso só vem depois que o backend aceita: um pedido vencido não pode mostrar "Permitido"
  Api.permissionAnswer(id, decision).then(
    () => toast(decision === "deny" ? "Negado." : decision === "session" ? "Permitido nesta sessão." : "Permitido uma vez."),
    failure);
}));

/* Leitura da memória: um pedido por vez, os outros esperam na fila */
const memoryDock = document.querySelector("#memory-request");
const memoryTitles = { profile: "Posso ler o seu perfil?", projects: "Posso ler os seus projetos?", memories: "Posso ler as suas memórias?" };
const memoryPages = { profile: "personalizacao", projects: "projetos", memories: "memoria" };
const memoryQueue = [];   // pedidos esperando a vez (o prazo de cada um já corre)
let memoryRequest = null; // o que está na tela
function showMemoryRequest(request) {
  revealRun();
  request.timer = expireAfter(request, () => { dropMemoryRequest(request); toast(EXPIRED_TOAST); });
  memoryQueue.push(request);
  if (!memoryRequest) nextMemoryRequest();
}
function nextMemoryRequest() {
  memoryRequest = memoryQueue.shift() || null;
  if (!memoryRequest) {
    const hadFocus = memoryDock.contains(document.activeElement);
    memoryDock.hidden = true;
    if (hadFocus) threadInput.focus();
    return;
  }
  document.querySelector("#memory-request-title").textContent = memoryTitles[memoryRequest.scopes[0]] || "Posso ler a sua memória?";
  document.querySelector("#memory-request-reason").textContent = memoryRequest.reason;
  memoryDock.hidden = false;
  focusRequest(memoryDock.querySelector('[data-memory-request="allow"]'));
  keepScrolledDown();
}
/** Tira o pedido da tela ou da fila e mostra o próximo. */
function dropMemoryRequest(request) {
  clearTimeout(request.timer);
  const queued = memoryQueue.indexOf(request);
  if (queued >= 0) memoryQueue.splice(queued, 1);
  if (memoryRequest === request) nextMemoryRequest();
}
/** A rodada acabou: os pedidos sem resposta não valem mais. */
function hideMemoryRequests() {
  [memoryRequest, ...memoryQueue].forEach(request => request && clearTimeout(request.timer));
  memoryQueue.length = 0;
  memoryRequest = null;
  nextMemoryRequest();
}
memoryDock.querySelectorAll("[data-memory-request]").forEach(button => button.addEventListener("click", () => {
  const request = memoryRequest;
  if (!request) return;
  const choice = button.dataset.memoryRequest;
  // "Ver o que está salvo" só abre a página: o pedido continua esperando a resposta
  if (choice === "see") { openSettings(memoryPages[request.scopes[0]] || "memoria"); return; }
  const allow = choice === "allow";
  dropMemoryRequest(request); // some já: um segundo clique não manda outra resposta
  Api.memoryGrantAnswer(request.id, allow ? request.scopes : []).then(
    () => toast(allow ? "Leitura permitida nesta sessão." : "Leitura negada."),
    failure);
}));

/* ---- Persistência das configurações ---- */
["#send-shortcut", "#reduce-motion", "#model-select", "#engine-select", "#agent-workdir", "#claude-user-config", "#experimental-effort", "#start-server", "#personalize-chat"].forEach(selector =>
  document.querySelector(selector).addEventListener("change", saveSettings));
document.querySelector("#agent-workdir-pick").addEventListener("click", () => {
  const field = document.querySelector("#agent-workdir");
  Api.workdirPick().then(path => {
    if (!path) return; // cancelou: nada muda
    field.value = path;
    if (!Api.inTauri) toast("Pasta de exemplo: o seletor nativo só existe no app.");
    // gravada, o botão da pasta (pasta.js) e o diagnóstico leem de novo
    saveSettings().then(() => document.dispatchEvent(new CustomEvent("ia:workspace")));
  }).catch(failure);
});

/* ---- Início ---- */
if (Api.inTauri) {
  // a bandeja do Windows pede uma tela (o painel do servidor) ao abrir esta janela
  Api.on("ia:navegar", route => { if (typeof route === "string") { closeComposerMenus(); navigate(route); } });
}
Api.settingsGet().then(applySettings).catch(failure);
loadModels();
Api.noticesTake().then(notices => { if (notices.length) toast(notices.join(" ")); }).catch(() => {});
pollModeState();
setInterval(() => { if (!document.hidden) pollModeState(); }, 3000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) pollModeState(); });
