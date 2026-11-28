"use strict";
/* Liga a interface do protótipo ao Api (api.js). Carregado depois de painel.js e configuracoes.js. */
const engineIds = { OpenCode: "opencode", "Claude Agent": "claude", Codex: "codex" };
const memoryScopeIds = { Perfil: "profile", Projetos: "projects", "Memórias": "memories" };
const modelsByName = new Map();
const modelOptionTemplate = document.querySelector("#model-menu [data-model-option]").cloneNode(true);
const conversationHistory = new Map();
let allModels = [];
let modelsLoaded = false;
let savedSettings = null;
let activeRun = null;
let pendingPermissionId = null;
let pendingMemoryId = null;
let memoryReturnRoute = "inicio";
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
    fullName: currentFullname,
    sendShortcut: document.querySelector("#send-shortcut").value,
    reduceMotion: document.querySelector("#reduce-motion").checked,
    model: !inAgentMode() && picked ? picked.id : base.model,
    agentModel: inAgentMode() && picked ? picked.id : base.agentModel,
    engine: engineIds[document.querySelector("#engine-select").value] || "opencode",
    effort,
    agentWorkdir: document.querySelector("#agent-workdir").value.trim()
  };
}
function saveSettings() {
  Api.settingsSave(currentSettings()).then(saved => { savedSettings = saved; }).catch(error => {
    failure(error);
    if (savedSettings) applySettings(savedSettings); // volta ao que está gravado
  });
}
function applySettings(s) {
  savedSettings = s;
  currentNickname = s.nickname || "Usuário"; currentFullname = s.fullName || "";
  profileNickname.value = currentNickname; profileFullname.value = currentFullname;
  renderProfile(); updateProfileDraft();
  document.querySelector("#send-shortcut").value = s.sendShortcut;
  document.querySelector("#reduce-motion").checked = s.reduceMotion;
  app.dataset.reduceMotion = String(s.reduceMotion);
  document.querySelector("#agent-workdir").value = s.agentWorkdir || "";
  const engineSelect = document.querySelector("#engine-select");
  const engine = Object.keys(engineIds).find(name => engineIds[name] === s.engine);
  if (engine) engineSelect.value = engine;
  document.querySelector("#settings-engine-name").textContent = engineSelect.value;
  effort = s.effort;
  const effortName = { low: "Baixo", medium: "Médio", high: "Alto" }[effort] || "Médio";
  document.querySelector("#effort-name").textContent = effortName;
  document.querySelector("#model-effort").setAttribute("aria-label", "Esforço: " + effortName);
  document.querySelectorAll("[data-effort-option]").forEach(item => item.setAttribute("aria-checked", String(item.dataset.effortOption === effort)));
  renderModels();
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
  const anchor = menu.querySelector("#model-effort");
  visible.forEach(model => {
    const option = modelOptionTemplate.cloneNode(true);
    option.dataset.modelOption = model.name;
    option.firstElementChild.firstChild.textContent = model.name;
    option.querySelector("small").textContent = model.description;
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
  document.querySelector("#server-state").textContent = !state.serverOnline ? "Não está rodando" : busy ? "Ocupado" : "Rodando";
  if (state.serverOnline && (!modelsLoaded || serverWasOnline === false)) loadModels();
  serverWasOnline = state.serverOnline;
}
function pollModeState() { Api.modeState().then(applyModeState).catch(() => {}); }
["click", "keydown"].forEach(type => document.addEventListener(type, event => {
  const blocked = document.querySelector('[data-mode-option][aria-disabled="true"]');
  if (!blocked) return;
  const option = event.target.closest && event.target.closest("[data-mode-option]");
  if (!option) return;
  if (type === "click" && option.getAttribute("aria-disabled") !== "true") return;
  if (type === "keydown" && !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
  event.stopPropagation(); event.preventDefault();
  if (type === "click") toast(blocked.title);
}, true));

/* ---- Envio, stream e cancelamento ---- */
function setRunning(running) {
  // Parar ocupa o lugar de Enviar enquanto há resposta, para a barra do compositor não quebrar linha.
  document.querySelectorAll(".pg-composer__stop").forEach(button => { button.hidden = !running; });
  document.querySelectorAll(".pg-composer__send").forEach(button => { button.hidden = running; });
}
function stopRun() { if (activeRun) Api.chatCancel(activeRun.id).catch(failure); }
document.querySelectorAll(".pg-composer__stop").forEach(button => button.addEventListener("click", stopRun));

function startRun({ mode, conversationId, text, target }) {
  const model = selectedModel();
  const run = { id: Api.newRunId(), target, fresh: true, mode, conversationId, text, answer: "", reasoning: null };
  if (!model) { target.textContent = "Nenhum modelo disponível. Verifique se o servidor local está rodando."; failure(target.textContent); return; }
  activeRun = run; setRunning(true);
  if (mode === "agent") document.querySelector(".activity-stack").replaceChildren();
  const req = {
    runId: run.id, mode, conversationId, text, effort, model: model.id,
    engine: mode === "agent" ? (engineIds[document.querySelector("#engine-select").value] || "opencode") : null,
    history: mode === "chat" ? (conversationHistory.get(conversationId) || []).slice() : []
  };
  Api.chatSend(req, event => handleChatEvent(run, event)).catch(failure).finally(() => {
    if (activeRun === run) { activeRun = null; setRunning(false); }
    pollModeState();
  });
}
function clearPlaceholder(run) { if (run.fresh) { run.target.textContent = ""; run.fresh = false; } }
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
  switch (event.type) {
    case "queued": toast("Na fila: posição " + event.position + "."); break;
    case "started": clearPlaceholder(run); break;
    case "delta":
      clearPlaceholder(run);
      run.answer += event.text; run.target.textContent += event.text; keepScrolledDown();
      break;
    case "reasoning": appendReasoning(run, event.text); keepScrolledDown(); break;
    case "tool": renderTool(event); keepScrolledDown(); break;
    case "usage": run.usage = event; break;
    case "notice": toast(event.message); break;
    case "permissionRequest": showPermission(event); break;
    case "memoryGrantRequest": showMemoryRequest(event); break;
    case "done":
      if (event.reason === "cancelled") toast("Resposta interrompida.");
      else if (run.mode === "chat") {
        const list = conversationHistory.get(run.conversationId) || [];
        list.push({ role: "user", content: run.text }, { role: "assistant", content: run.answer });
        conversationHistory.set(run.conversationId, list);
      }
      break;
    case "error":
      if (run.fresh) clearPlaceholder(run), run.target.textContent = event.message;
      failure(event.message);
      break;
  }
}
document.addEventListener("keydown", event => {
  if (event.key !== "Escape" || !activeRun || dialog.open || document.querySelector(":popover-open")) return;
  stopRun();
});

/* ---- Permissão do agente ---- */
function showPermission(request) {
  pendingPermissionId = request.id;
  resetPermission();
  document.querySelector("#permission-title").textContent = request.title;
  document.querySelector(".permission-heading .pg-ask__who").textContent = request.who;
  document.querySelector(".pg-ask__what").textContent = request.command;
  document.querySelector(".permission-description").textContent = request.description;
  document.querySelector(".permission-options__body .permission-description").replaceChildren(
    "Somente ", Object.assign(document.createElement("strong"), { textContent: request.command }),
    ", neste projeto, com o motor selecionado. A regra vale até esta sessão do agente terminar.");
  document.querySelector("#permission-title").scrollIntoView({ block: "nearest" });
}
document.querySelectorAll("[data-permission]").forEach(el => el.addEventListener("click", () => {
  const decision = el.dataset.permission;
  if (pendingPermissionId) Api.permissionAnswer(pendingPermissionId, decision).catch(failure);
  pendingPermissionId = null;
  // o painel.js mostra o texto de demonstração; aqui entra o texto verdadeiro
  const result = document.querySelector("#permission-result");
  result.textContent = decision === "deny" ? "Negado. O agente foi informado e não executou a ação."
    : decision === "session" ? "Permitido para esta sessão do agente." : "Permitido uma vez.";
}));

/* ---- Pedido de memória ---- */
const memoryConfirmLabel = document.querySelector("#memory-confirm").textContent;
function showMemoryRequest(request) {
  pendingMemoryId = request.id;
  memoryReturnRoute = activeRoute === "memoria" ? memoryReturnRoute : activeRoute;
  document.querySelectorAll("[data-memory]").forEach(row => {
    const wanted = request.scopes.includes(memoryScopeIds[row.dataset.memory]);
    if ((row.getAttribute("aria-pressed") === "true") !== wanted) row.click();
  });
  document.querySelector(".memory-summary .pg-ask__who").textContent = request.reason;
  document.querySelector("#memory-confirm").textContent = "Permitir leitura";
  document.querySelector("#memory-deny").hidden = false;
  navigate("memoria");
}
function finishMemoryAnswer() {
  pendingMemoryId = null;
  document.querySelector("#memory-confirm").textContent = memoryConfirmLabel;
  document.querySelector("#memory-deny").hidden = true;
  navigate(memoryReturnRoute);
  memoryReturnRoute = "inicio";
}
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
document.querySelector("#profile-form").addEventListener("submit", () => { if (profileNickname.value.trim()) saveSettings(); });
["#send-shortcut", "#reduce-motion", "#model-select", "#engine-select", "#agent-workdir"].forEach(selector =>
  document.querySelector(selector).addEventListener("change", saveSettings));
document.querySelectorAll("[data-effort-option]").forEach(option => option.addEventListener("click", saveSettings));

/* ---- Início ---- */
if (Api.inTauri) {
  document.querySelector("#environment-note").textContent = "Os modelos vêm do servidor local. O chat lista os modelos de chat e o agente, os liberados para agente (modelos.toml).";
  document.querySelector(".memory-summary .pg-ask__who").textContent = "O agente só lê o que você liberar, e cada leitura fica registrada.";
}
Api.settingsGet().then(applySettings).catch(failure);
loadModels();
Api.noticesTake().then(notices => { if (notices.length) toast(notices.join(" ")); }).catch(() => {});
pollModeState();
setInterval(pollModeState, 3000);
