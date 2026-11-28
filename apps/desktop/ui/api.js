"use strict";
/*
 * Costura entre a interface e o backend (Api).
 *
 * Dentro do Tauri, cada chamada vira um `invoke` para um comando Rust do app
 * (ver src/commands.rs). Fora do Tauri (a pasta aberta num navegador comum),
 * as mesmas funções devolvem dados de demonstração iguais aos do protótipo.
 *
 * Contrato (JSON em camelCase, espelhando src/backend.rs):
 *   Settings    { nickname, fullName, sendShortcut: "enter"|"ctrl-enter", reduceMotion, model (chat), agentModel, engine, effort, agentWorkdir }
 *   ModelInfo   { id, name, description, agentCapable, role: "chat"|"agent"|"both" }
 *   ChatRequest { runId, mode: "chat"|"agent", conversationId, model (id), engine|null, effort, text, history: [{ role: "user"|"assistant", content }] }
 *   ChatEvent   { type: "queued", position } | { type: "started" } | { type: "delta", text } | { type: "reasoning", text }
 *             | { type: "usage", promptTokens, completionTokens } | { type: "notice", message }
 *             | { type: "tool", id, title|null, kind|null, status|null: "pending"|"running"|"complete"|"failed", detail|null }
 *             | { type: "permissionRequest", id, title, command, description, who }
 *             | { type: "memoryGrantRequest", id, scopes: ["profile"|"projects"|"memories"], reason }
 *             | { type: "done", reason: "completed"|"cancelled" } | { type: "error", message }
 *   ModeState   { holder: "free"|"chat"|"agent", chatAvailable, agentAvailable, reason|null, queuePosition|null, serverOnline }
 */
(function () {
  const core = window.__TAURI__ && window.__TAURI__.core;
  const inTauri = Boolean(core && typeof core.invoke === "function");

  const demoModels = [
    { id: "qwen-3.8", name: "Qwen 3.8", description: "Modelo local", agentCapable: true, role: "both" },
    { id: "inkling-2-mini", name: "Inkling 2 Mini", description: "Modelo local", agentCapable: false, role: "chat" }
  ];
  const demoDefaults = {
    nickname: "Usuário", fullName: "", sendShortcut: "enter", reduceMotion: false,
    model: "qwen-3.8", agentModel: "qwen-3.8", engine: "opencode", effort: "medium", agentWorkdir: ""
  };
  const demoChatAnswer = "Esta é uma resposta de demonstração, enviada em pedaços como o servidor local faria. Na aplicação, o modelo escolhido responde aqui, com a mesma tipografia e os controles desta conversa.";
  const demoAgentAnswer = "Vou conferir a organização do projeto e validar os testes. Antes de executar um comando, peço a sua permissão.";
  const demoCancelled = new Set();
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

  function newRunId() {
    return (crypto.randomUUID && crypto.randomUUID()) || "run-" + Date.now() + "-" + Math.random().toString(16).slice(2);
  }
  function storage() { try { return window.localStorage; } catch { return null; } }

  async function demoSettingsGet() {
    const store = storage();
    try { return { ...demoDefaults, ...JSON.parse((store && store.getItem("ia_sh_2.settings")) || "{}") }; }
    catch { return { ...demoDefaults }; }
  }
  async function demoSettingsSave(settings) {
    const store = storage();
    try { if (store) store.setItem("ia_sh_2.settings", JSON.stringify(settings)); } catch { /* sem armazenamento */ }
    return settings;
  }
  async function demoChatSend(req, onEvent) {
    const agent = req.mode === "agent";
    onEvent({ type: "started" });
    const words = (agent ? demoAgentAnswer : demoChatAnswer).split(" ");
    for (const word of words) {
      if (demoCancelled.delete(req.runId)) { onEvent({ type: "done", reason: "cancelled" }); return; }
      await sleep(35);
      onEvent({ type: "delta", text: word + " " });
    }
    if (agent) {
      onEvent({ type: "permissionRequest", id: "demo-permission", title: "Posso executar este comando?",
        command: "cargo test --workspace", description: "Executa os testes do projeto. O resultado aparece nesta conversa.",
        who: "Agente · no projeto IA_SH_2" });
    } else if (/mem[óo]ria/i.test(req.text)) {
      onEvent({ type: "memoryGrantRequest", id: "demo-memory", scopes: ["profile", "projects"],
        reason: "O modelo pediu contexto sobre você para responder melhor." });
    }
    onEvent({ type: "done", reason: "completed" });
  }

  const call = (name, args) => core.invoke(name, args);

  window.Api = {
    inTauri,
    newRunId,
    /** Lê as configurações salvas. */
    settingsGet: () => inTauri ? call("settings_get") : demoSettingsGet(),
    /** Salva as configurações completas e devolve o que foi gravado. */
    settingsSave: settings => inTauri ? call("settings_save", { settings }) : demoSettingsSave(settings),
    /** Lista os modelos disponíveis. */
    modelsList: async () => inTauri ? call("models_list") : demoModels,
    /**
     * Envia uma mensagem (chat ou agente). `onEvent` recebe cada ChatEvent;
     * a promessa resolve quando o stream termina.
     */
    chatSend(req, onEvent) {
      if (!inTauri) return demoChatSend(req, onEvent);
      const channel = new core.Channel();
      channel.onmessage = onEvent;
      return call("chat_send", { req, onEvent: channel });
    },
    /** Interrompe uma resposta em andamento. */
    chatCancel(runId) {
      if (!inTauri) { demoCancelled.add(runId); return Promise.resolve(); }
      return call("chat_cancel", { runId });
    },
    /** Estado do árbitro: quem usa o servidor e o que está disponível. */
    modeState: async () => inTauri ? call("mode_state")
      : { holder: "free", chatAvailable: true, agentAvailable: true, reason: null, queuePosition: null, serverOnline: true },
    /** Avisos de inicialização (cada um sai uma vez). */
    noticesTake: async () => inTauri ? call("notices_take") : [],
    /** Resposta a um pedido de permissão do agente: decision = "once" | "session" | "deny". */
    permissionAnswer: (requestId, decision) => inTauri ? call("permission_answer", { answer: { requestId, decision } }) : Promise.resolve(),
    /** Resposta a um pedido de memória: scopes = os trechos liberados (vazio = negado). */
    memoryGrantAnswer: (requestId, scopes) => inTauri ? call("memory_grant_answer", { answer: { requestId, scopes } }) : Promise.resolve()
  };
})();
