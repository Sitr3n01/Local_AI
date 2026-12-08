"use strict";
/* Liga a interface do protótipo ao Api (api.js). Carregado depois de painel.js e configuracoes.js. */
const engineIds = { OpenCode: "opencode", "Claude Agent": "claude", Codex: "codex" };
const memoryScopeIds = { Perfil: "profile", Projetos: "projects", "Memórias": "memories" };
const modelsByName = new Map();
const modelOptionTemplate = document.querySelector("#model-menu [data-model-option]").cloneNode(true);
let allModels = [];
let modelsLoaded = false;
let savedSettings = null;
let activeRun = null;
let pendingPermissionId = null;
// O modo de permissão do agente: ask, edits, plan ou full (pasta.js mostra e troca; o padrão é perguntar)
let agentPermissionMode = "ask";
let pendingMemoryId = null;
let memoryDialogForRequest = false; // as configurações abriram só para o pedido de memória
let memoryWhoBefore = null;          // a frase do acesso antes do motivo do pedido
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
  profileNickname.value = currentNickname;
  renderProfile(); updateProfileDraft();
  document.querySelector("#send-shortcut").value = s.sendShortcut;
  document.querySelector("#reduce-motion").checked = s.reduceMotion;
  app.dataset.reduceMotion = String(s.reduceMotion);
  const workdir = document.querySelector("#agent-workdir");
  workdir.value = s.agentWorkdir || "";
  document.dispatchEvent(new CustomEvent("ia:workspace")); // o botão da pasta (pasta.js) mostra a padrão
  document.querySelector("#claude-user-config").checked = s.claudeLoadUserConfig !== false;
  document.querySelector("#start-server").checked = s.startServer !== false;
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
function renderModels(models) {
  if (models) allModels = models;
  const visible = modelsForMode();
  modelsByName.clear(); visible.forEach(model => modelsByName.set(model.name, model));
  const select = document.querySelector("#model-select");
  const placeholder = allModels.length ? "Nenhum modelo para este modo" : "Servidor desligado";
  select.replaceChildren(...(visible.length ? visible.map(model => new Option(model.name, model.name)) : [new Option(placeholder, placeholder)]));
  const menu = document.querySelector("#model-menu");
  menu.querySelectorAll("[data-model-option]").forEach(option => option.remove());
  const anchor = menu.querySelector("#model-context");
  visible.forEach(model => {
    const option = modelOptionTemplate.cloneNode(true);
    option.dataset.modelOption = model.name;
    option.firstElementChild.firstChild.textContent = model.name;
    option.addEventListener("click", () => { select.value = model.name; syncEnvironment(); saveSettings(); closeComposerMenu("#model-menu"); });
    menu.insertBefore(option, anchor);
  });
  const wanted = savedSettings && (inAgentMode() ? savedSettings.agentModel : savedSettings.model);
  const pick = visible.find(model => model.id === wanted) || visible[0];
  if (pick) select.value = pick.name;
  syncEnvironment();
}
function loadModels() {
  return Api.modelsList().then(models => { modelsLoaded = true; renderModels(models); }).catch(error => {
    modelsLoaded = false;
    if (!allModels.length) renderModels([]);
    failure(error);
  });
}
new MutationObserver(() => renderModels()).observe(document.querySelector("[data-composer-mode]"), { attributes: true, attributeFilter: ["data-mode"] });

/* ---- Estado dos modos e do servidor (árbitro) ---- */
function applyModeState(state) {
  noteReloading(state.reloading || null);
  const available = { Chat: state.chatAvailable, Agente: state.agentAvailable };
  document.querySelectorAll("[data-mode-option]").forEach(option => {
    const ok = available[option.dataset.modeOption];
    option.setAttribute("aria-disabled", String(!ok));
    option.title = ok ? "" : (state.reason || "Indisponível no momento.");
  });
  if (state.queuePosition !== lastQueuePosition && state.queuePosition != null) toast("Na fila: posição " + state.queuePosition + ".");
  lastQueuePosition = state.queuePosition;

  const pill = document.querySelector("#server-pill");
  const busy = state.serverOnline && !state.chatAvailable && !state.agentAvailable;
  pill.hidden = state.serverOnline && !busy;
  document.querySelector("#server-pill-text").textContent = state.serverOnline ? "Servidor ocupado" : "Servidor desligado";
  pill.title = state.reason || "";
  if (state.serverOnline && (!modelsLoaded || serverWasOnline === false)) loadModels();
  serverWasOnline = state.serverOnline;
}
function pollModeState() { Api.modeState().then(applyModeState).catch(() => {}); }
["click", "keydown"].forEach(type => document.addEventListener(type, event => {
  const option = event.target.closest && event.target.closest("[data-mode-option]");
  if (!option || option.getAttribute("aria-disabled") !== "true") return;
  if (type === "keydown" && !["Enter", " "].includes(event.key)) return;
  event.stopPropagation(); event.preventDefault();
  toast(option.title || "Indisponível no momento.");
}, true));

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
    target.textContent = "Nenhum modelo disponível. Verifique se o servidor local está rodando.";
    failure(target.textContent); refreshConversations(); return;
  }
  activeRun = run; setRunning(true);
  run.target.dataset.waiting = "true"; // três pontos até chegar texto, raciocínio ou ferramenta
  if (mode === "agent") {
    document.querySelector(".activity-stack").replaceChildren();
    hidePermission();
  }
  const req = {
    runId: run.id, mode, conversationId, text, attachments, effort, model: model.id, projectId, context, retry,
    permissionMode: mode === "agent" ? agentPermissionMode : null,
    engine: mode === "agent" ? (engineIds[document.querySelector("#engine-select").value] || "opencode") : null,
    history: []
  };
  Api.chatSend(req, event => handleChatEvent(run, event)).catch(failure).finally(() => {
    delete run.target.dataset.waiting; hideRunStatus(run);
    // a rodada acabou: um pedido sem resposta não vale mais
    if (run.mode === "agent") hidePermission();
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
      if (activeRun) { toast("Espere a resposta terminar ou toque em Parar."); return; }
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
    const head = document.createElement("summary"); head.className = "pg-tool__head";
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
  if (event.detail) item.querySelector(".pg-tool__body").textContent = event.detail;
}
function handleChatEvent(run, event) {
  noteRunMetrics(run, event); // velocidade e anel de contexto (servidor.js)
  if (!["queued", "started", "context", "usage", "metrics", "notice", "status"].includes(event.type)) delete run.target.dataset.waiting;
  switch (event.type) {
    case "queued": toast("Na fila: posição " + event.position + "."); break;
    case "started": clearPlaceholder(run); break;
    case "delta":
      clearPlaceholder(run); clearContextGrowing();
      run.answer += event.text;
      if (run.mode === "agent") AgentAnswer.stream(run.target, run.answer);
      else { run.target.textContent += event.text; keepScrolledDown(); }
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
      if (event.refusal) { showRefusal(run, event); break; }
      // retract: o texto mostrado era o próprio erro (o Codex devolve o erro do servidor como resposta)
      if (run.fresh || event.retract) {
        clearPlaceholder(run);
        AgentAnswer.literal(run.target, event.message);
      }
      failure(event.message);
      break;
  }
}
document.addEventListener("keydown", event => {
  if (event.key !== "Escape" || !activeRun || dialog.open || document.querySelector(":popover-open")) return;
  stopRun();
});

/* ---- Permissão do agente: um painel preso ao compositor, que continua o contorno da caixa de texto ---- */
const permissionDock = document.querySelector("#permission-section");
function showPermission(request) {
  pendingPermissionId = request.id;
  // o pedido aparece na conversa do agente: se o usuário foi para outra tela, volta para ela
  if (activeRun && activeRun.route !== activeRoute) navigate(activeRun.route);
  document.querySelector("#permission-title").textContent = request.title;
  document.querySelector("#permission-who").textContent = request.who;
  document.querySelector("#permission-what").textContent = request.command;
  const description = document.querySelector("#permission-description");
  description.textContent = request.description || "";
  description.hidden = !request.description;
  document.querySelector("#permission-session").title =
    `Só ${request.command}, neste projeto e com este motor, até a sessão do agente terminar.`;
  permissionDock.hidden = false;
  // sem roubar o foco de quem está escrevendo uma instrução
  if (!document.activeElement || !document.activeElement.matches("textarea, input")) {
    permissionDock.querySelector('[data-permission="once"]').focus();
  }
  keepScrolledDown();
}
function hidePermission() {
  pendingPermissionId = null;
  const hadFocus = permissionDock.contains(document.activeElement);
  permissionDock.hidden = true;
  if (hadFocus) threadInput.focus();
}
permissionDock.querySelectorAll("[data-permission]").forEach(el => el.addEventListener("click", () => {
  const decision = el.dataset.permission;
  if (pendingPermissionId) Api.permissionAnswer(pendingPermissionId, decision).catch(failure);
  hidePermission();
  toast(decision === "deny" ? "Negado: o agente não executou a ação."
    : decision === "session" ? "Permitido nesta sessão do agente." : "Permitido uma vez.");
}));

/* ---- Pedido de memória ---- */
const memoryConfirmLabel = document.querySelector("#memory-confirm").textContent;
function showMemoryRequest(request) {
  pendingMemoryId = request.id;
  document.querySelectorAll("[data-memory]").forEach(row => {
    const wanted = request.scopes.includes(memoryScopeIds[row.dataset.memory]);
    if ((row.getAttribute("aria-pressed") === "true") !== wanted) row.click();
  });
  const who = document.querySelector(".memory-summary .pg-ask__who");
  if (memoryWhoBefore === null) memoryWhoBefore = who.textContent;
  who.textContent = request.reason;
  document.querySelector("#memory-confirm").textContent = "Permitir leitura";
  document.querySelector("#memory-deny").hidden = false;
  // a memória mora nas configurações: o pedido abre o painel Memória, com o acesso em destaque
  memoryDialogForRequest = !dialog.open;
  if (dialog.open) showSettings("memoria"); else openSettings("memoria");
}
function finishMemoryAnswer() {
  pendingMemoryId = null;
  document.querySelector("#memory-confirm").textContent = memoryConfirmLabel;
  document.querySelector("#memory-deny").hidden = true;
  if (memoryWhoBefore !== null) { document.querySelector(".memory-summary .pg-ask__who").textContent = memoryWhoBefore; memoryWhoBefore = null; }
  if (memoryDialogForRequest && dialog.open) dialog.close();
  memoryDialogForRequest = false;
}
// fechar as configurações com um pedido sem resposta conta como negar (falha fechada)
dialog.addEventListener("close", () => {
  if (pendingMemoryId === null) return;
  Api.memoryGrantAnswer(pendingMemoryId, []).catch(failure);
  toast("Acesso à memória negado.");
  finishMemoryAnswer();
});
document.querySelector("#memory-confirm").addEventListener("click", () => {
  const scopes = selectedMemories().map(label => memoryScopeIds[label]);
  const answeringRequest = pendingMemoryId !== null;
  Api.memoryGrantAnswer(pendingMemoryId, scopes).catch(failure);
  toast(answeringRequest ? "Leitura permitida: " + selectedMemories().join(", ") + "." : "Liberado para a próxima conversa: " + selectedMemories().join(", ") + ".");
  finishMemoryAnswer();
});
document.querySelector("#memory-deny").addEventListener("click", () => {
  Api.memoryGrantAnswer(pendingMemoryId, []).catch(failure);
  toast("Acesso à memória negado.");
  finishMemoryAnswer();
});

/* ---- Persistência das configurações ---- */
document.querySelector("#profile-form").addEventListener("submit", () => {
  if (!profileNickname.value.trim()) return;
  saveSettings().then(ok => {
    if (!Api.inTauri) return; // a prévia já disse que vale nesta aba
    profileStatus.textContent = ok ? "Alterações salvas." : "Não foi possível salvar.";
  });
});
["#send-shortcut", "#reduce-motion", "#model-select", "#engine-select", "#agent-workdir", "#claude-user-config", "#experimental-effort", "#start-server"].forEach(selector =>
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
  document.querySelector(".memory-summary .pg-ask__who").textContent = "O agente só lê o que você liberar, e cada leitura fica registrada.";
  // a bandeja do Windows pede uma tela (o painel do servidor) ao abrir esta janela
  Api.on("ia:navegar", route => { if (typeof route === "string") { closeComposerMenus(); navigate(route); } });
}
Api.settingsGet().then(applySettings).catch(failure);
loadModels();
Api.noticesTake().then(notices => { if (notices.length) toast(notices.join(" ")); }).catch(() => {});
pollModeState();
setInterval(pollModeState, 3000);
