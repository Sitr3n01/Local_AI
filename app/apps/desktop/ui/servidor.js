"use strict";
/*
 * Painel do servidor (direita) e indicadores do compositor (velocidade e anel de contexto).
 *
 * O painel lê Api.serverSnapshot() (ServerView, ver api.js) a cada 2 s enquanto está aberto.
 * Como o monitor do servidor, ele descreve um modelo por vez, a "lente": o que está carregando,
 * senão o escolhido no painel, senão o do compositor, senão o carregado, senão o público.
 * Formatos, nomes, o veredicto "cabe / não cabe" e as barras vêm de servidor-comum.js.
 * Ação no servidor: só ejetar o modelo (server_unload); carregar, trocar e iniciar ficam na bandeja.
 *
 * O anel e a velocidade vêm dos ChatEvent de cada rodada (ligacao.js chama noteRunMetrics):
 * `context` dá a janela, `usage` os tokens e `metrics` (motores de agente) os dois.
 */
const serverPanel = (function () {
  const panel = document.querySelector("#server-panel");
  const openButton = document.querySelector("#open-server");
  const closeButton = document.querySelector("#close-server");
  const scrim = document.querySelector("#server-scrim");
  const storeKey = "ia_sh_2.serverPanel";
  const wide = () => matchMedia("(min-width: 1101px)").matches;
  const { el, isNum, one, whole, formatCount, formatWindow, formatSpeed, formatRate, fit, fitLine, resources, amountText } = ServidorComum;
  let snapshot = null;
  let pickedModel = null; // escolhido na lista do painel; vale até fechar o painel
  let pollTimer = null;
  let failures = 0;

  const nameOf = id => ServidorComum.modelName(snapshot, id);

  /* ---- Abrir e fechar ---- */
  function setOpen(open, { remember = true, focus = false } = {}) {
    app.classList.toggle("server-open", open);
    scrim.hidden = !open || wide();
    openButton.setAttribute("aria-expanded", String(open));
    if (remember && wide()) { try { localStorage.setItem(storeKey, open ? "1" : "0"); } catch { /* sem armazenamento */ } }
    clearInterval(pollTimer); pollTimer = null;
    if (open) { refresh(); pollTimer = setInterval(() => { if (!document.hidden) refresh(); }, 2000); }
    else pickedModel = null;
    if (focus) (open ? closeButton : openButton).focus();
  }
  const isOpen = () => app.classList.contains("server-open");
  document.addEventListener("visibilitychange", () => { if (!document.hidden && isOpen()) refresh(); });
  openButton.addEventListener("click", () => setOpen(true, { focus: true }));
  closeButton.addEventListener("click", () => setOpen(false, { focus: true }));
  scrim.addEventListener("click", () => setOpen(false));
  // ao estreitar a janela com o painel aberto, ele vira gaveta e ganha o fundo que fecha
  matchMedia("(min-width: 1101px)").addEventListener("change", () => { scrim.hidden = !isOpen() || wide(); });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && isOpen() && !wide() && !document.querySelector(":popover-open")) setOpen(false, { focus: true });
  });

  function refresh() {
    Api.serverSnapshot().then(view => { failures = 0; snapshot = view; render(); announce(); }).catch(() => {
      failures += 1;
      if (failures >= 2) { snapshot = null; render(); announce(); }
    });
  }

  /** Avisa quem mostra o modelo carregado (a marca no menu de modelos, em ligacao.js). */
  const announce = () => document.dispatchEvent(new CustomEvent("ia:server"));
  window.ServerView = {
    /** O id do modelo na memória do servidor, ou `null` (servidor fora do ar ou sem modelo). */
    loadedModelId: () => (snapshot && snapshot.online && snapshot.activeModel) || null,
    refresh: () => refresh()
  };

  /* ---- Lente e veredicto (as mesmas regras do monitor, em servidor-comum.js) ---- */
  function lens() {
    const chosen = ServidorComum.composer();
    return ServidorComum.lens(snapshot, { picked: pickedModel, composerId: chosen ? chosen.id : null });
  }

  /* ---- Desenho ---- */
  function bar(name, value, fillPart, addPart, note) {
    const meter = el("div", { class: "server-meter", role: "img", "aria-label": name + ": " + value });
    const clamp = part => Math.max(0, Math.min(1, part || 0));
    meter.append(el("span", { class: "server-meter__fill", style: "width:" + (clamp(fillPart) * 100).toFixed(1) + "%" }));
    if (addPart > 0) {
      const start = clamp(fillPart);
      meter.append(el("span", { class: "server-meter__add", style: "left:" + (start * 100).toFixed(1) + "%;width:" + ((clamp(fillPart + addPart) - start) * 100).toFixed(1) + "%" }));
      if (fillPart + addPart > 1) meter.dataset.over = "true";
    }
    return el("div", { class: "server-bar" },
      el("div", { class: "server-bar__head" }, el("span", { class: "server-bar__name", text: name }), el("span", { class: "server-bar__value", text: value })),
      meter, note ? el("p", { class: "server-bar__note", text: note }) : null);
  }
  function renderBars(model) {
    const bars = document.querySelector("#server-bars");
    // sem o monitor, o servidor só informa a VRAM: as outras barras somem e o rodapé explica
    if (!snapshot.hardware) { bars.replaceChildren(el("p", { class: "server-bar__note", text: "Sem o monitor do servidor: a máquina não está sendo medida agora." })); return; }
    bars.replaceChildren(...resources(snapshot, model).map(r => bar(r.name, amountText(r), r.fill, r.add, r.key === "gpu" ? "" : r.note)));
  }
  /** O estado do servidor em título e detalhe (a frase é a de servidor-comum.js). */
  function phaseText() {
    const chosen = ServidorComum.composer();
    return ServidorComum.phaseText(snapshot, { selectedName: chosen ? chosen.name : null });
  }
  function sensor(term, value) { return el("div", null, el("dt", { text: term }), el("dd", { text: value })); }
  function renderSensors() {
    const hw = snapshot.hardware || {};
    const last = snapshot.live || snapshot.lastRequest;
    const metrics = currentMetrics();
    const speed = last && isNum(last.tokensPerSecond) ? last.tokensPerSecond : metrics && metrics.speed;
    // o contexto é o da conversa aberta (medido pela rodada: `usage` no chat, `metrics` no agente)
    const used = metrics && isNum(metrics.used) ? metrics.used : null;
    const span = (metrics && metrics.window) || defaultWindow();
    const list = [
      sensor("Velocidade", formatSpeed(speed)),
      sensor("Contexto", used !== null ? formatCount(used) + (span ? " de " + formatWindow(span) : "") : "–")
    ];
    if (isNum(hw.gpuTempC)) list.push(sensor("Temperatura", whole(hw.gpuTempC) + " °C"));
    if (isNum(hw.powerW)) list.push(sensor("Energia", whole(hw.powerW) + " W"));
    if (isNum(hw.vramSharedMiB)) list.push(sensor("Memória compartilhada", one(hw.vramSharedMiB / 1024) + " GiB"));
    if (isNum(hw.diskBytesPerSecond)) list.push(sensor("Disco", formatRate(hw.diskBytesPerSecond)));
    if (snapshot.queue && snapshot.queue.queued) list.push(sensor("Fila", snapshot.queue.queued + " esperando"));
    document.querySelector("#server-sensors").replaceChildren(...list);
  }
  function renderModels(focus) {
    const list = document.querySelector("#server-models");
    const focusedModel = list.contains(document.activeElement) ? document.activeElement.dataset.modelId : null;
    document.querySelector("#server-models-count").textContent = snapshot.models.length ? snapshot.models.length + (snapshot.models.length === 1 ? " modelo" : " modelos") : "";
    list.replaceChildren(...snapshot.models.map(model => {
      const verdict = fit(model);
      const row = el("button", { type: "button", class: "server-model", "data-model-id": model.id, "aria-pressed": String(Boolean(focus && focus.id === model.id)),
        title: "Ver os recursos para este modelo" + (verdict.raw ? " (motivo: " + verdict.raw + ")" : "") },
        el("span", { class: "server-model__top" }, el("span", { class: "server-model__name", text: model.name || model.id }),
          el("span", { class: "server-tag", "data-tone": verdict.tone, text: verdict.tag })),
        fitLine(verdict) ? el("span", { class: "server-model__note", text: fitLine(verdict) }) : null);
      row.addEventListener("click", () => { pickedModel = model.id; render(); });
      return el("li", null, row);
    }));
    if (focusedModel) list.querySelector(`[data-model-id="${CSS.escape(focusedModel)}"]`)?.focus({ preventScroll: true });
  }
  /* ---- Tirar o modelo da memória (pedido do dono, 10/12): a mesma ação da bandeja ----
     Só aparece com um modelo carregado, e espera o servidor terminar o que está fazendo: com um
     pedido no meio, o servidor recusaria. */
  const unloadButton = document.querySelector("#server-unload");
  const BUSY_PHASES = ["loading", "prompt", "generating", "queued", "busy", "maintenance"];
  let unloading = false;
  function renderUnload() {
    const id = snapshot && snapshot.online ? snapshot.activeModel : null;
    unloadButton.hidden = !id;
    if (!id) return;
    const name = nameOf(id);
    const busy = BUSY_PHASES.includes(snapshot.phase);
    unloadButton.disabled = unloading || busy;
    const label = unloading ? "Tirando o " + name + " da memória…"
      : busy ? "Espere o servidor terminar para tirar o " + name + " da memória"
      : "Tirar o " + name + " da memória";
    unloadButton.setAttribute("aria-label", label);
    unloadButton.title = label;
  }
  unloadButton.addEventListener("click", () => {
    const id = snapshot && snapshot.online ? snapshot.activeModel : null;
    if (!id || unloading) return;
    const name = nameOf(id);
    unloading = true;
    renderUnload();
    Api.serverUnload(id)
      .then(() => toast(name + " saiu da memória."))
      .catch(error => toast(typeof error === "string" ? error : (error && error.message) || "Não foi possível tirar o modelo da memória."))
      .finally(() => { unloading = false; refresh(); });
  });
  function render() {
    renderUnload();
    const [phase, detail] = phaseText();
    document.querySelector("#server-phase").textContent = phase;
    document.querySelector("#server-phase-detail").textContent = detail;
    const load = document.querySelector("#server-load");
    load.hidden = !(snapshot && snapshot.phase === "loading" && isNum(snapshot.loadProgress));
    if (!load.hidden) document.querySelector("#server-load-fill").style.width = (snapshot.loadProgress * 100).toFixed(1) + "%";
    const sections = panel.querySelectorAll(".server-section");
    sections.forEach(section => { section.hidden = !snapshot || !snapshot.online; });
    const foot = document.querySelector("#server-foot");
    if (!snapshot || !snapshot.online) { foot.textContent = ""; renderMetrics(); return; }
    const focus = lens();
    const model = focus && snapshot.models.find(m => m.id === focus.id);
    // só "para o X": o porquê da escolha fica no title
    const lensNode = document.querySelector("#server-lens");
    lensNode.textContent = model ? "para o " + (model.name || model.id) : "";
    lensNode.title = model ? ServidorComum.lensWhy[focus.why] : "";
    const fitLine = document.querySelector("#server-fit");
    fitLine.hidden = !model;
    if (model) {
      const verdict = fit(model);
      const tag = document.querySelector("#server-fit-tag");
      tag.textContent = verdict.tag; tag.dataset.tone = verdict.tone;
      const fitText = document.querySelector("#server-fit-text");
      fitText.textContent = verdict.text; fitText.title = verdict.raw || "";
    }
    renderBars(model);
    renderSensors();
    const advice = snapshot.advisories || [];
    document.querySelector("#server-advice").hidden = !advice.length;
    document.querySelector("#server-advice-list").replaceChildren(...advice.map(item =>
      el("li", null, el("strong", { text: item.title }), item.detail ? el("span", { text: item.detail }) : null)));
    renderModels(focus);
    foot.textContent = snapshot.monitor ? "Dados do servidor e do monitor · a cada 2 s." : "Só os dados do servidor: o monitor não respondeu.";
  }

  /* ---- Velocidade e contexto de cada conversa ---- */
  const metricsByConversation = new Map();
  function currentMetrics() {
    const info = typeof routes !== "undefined" && routes[activeRoute];
    return info && info.conversationId ? metricsByConversation.get(info.conversationId) || null : null;
  }
  function defaultWindow() {
    const model = typeof selectedModel === "function" && selectedModel();
    const profile = model && model.profile;
    if (!profile || !profile.tiers || !profile.tiers.length) return null;
    // o degrau escolhido para o modelo (o 1M, por exemplo) ou, no automático, o teto
    const tier = activeTier(model);
    return tier ? tier.tokens : null;
  }
  function renderMetrics() {
    const m = currentMetrics();
    const span = (m && m.window) || defaultWindow();
    const used = m && isNum(m.used) ? m.used : null;
    const part = span ? Math.min(1, (used || 0) / span) : 0;
    const percent = !span ? "sem medição ainda" : used > 0 && part < 0.005 ? "menos de 1% cheia" : Math.round(part * 100) + "% cheia";
    const counts = span ? formatCount(used || 0) + " / " + formatWindow(span) + " tokens usados" : "";
    document.querySelectorAll("[data-context-ring]").forEach(ring => {
      ring.querySelector(".context-ring__fill").setAttribute("stroke-dasharray", (part * 100).toFixed(1) + " 100");
      ring.dataset.level = part >= 0.8 ? "high" : "normal";
      ring.querySelector("[data-ring-percent]").textContent = percent;
      ring.querySelector("[data-ring-tokens]").textContent = counts;
      ring.setAttribute("aria-label", "Janela de contexto: " + percent + (counts ? ", " + counts.replace(" / ", " de ") : ""));
    });
    const speed = m && isNum(m.speed) ? m.speed : null;
    document.querySelectorAll("[data-gen-speed]").forEach(node => {
      node.hidden = speed === null;
      node.textContent = speed === null ? "" : formatSpeed(speed);
      node.title = m && m.generating ? "Velocidade da geração agora" : "Velocidade da última resposta";
    });
  }
  document.addEventListener("ia:route", renderMetrics);
  // escolher outro contexto muda a janela da próxima rodada: a medida da anterior não vale mais
  document.addEventListener("ia:prefs", event => {
    if (event.detail && event.detail.saved) metricsByConversation.forEach(m => { delete m.window; });
    renderMetrics();
  });

  /** Chamado por ligacao.js a cada ChatEvent: guarda a janela, os tokens e a velocidade da conversa. */
  function noteRunMetrics(run, event) {
    if (!run.conversationId) return;
    const m = metricsByConversation.get(run.conversationId) || {};
    metricsByConversation.set(run.conversationId, m);
    const now = performance.now();
    switch (event.type) {
      case "started": Object.assign(m, { generating: true, firstAt: null, pieces: 0, usageSpeed: false }); break;
      case "context": if (isNum(event.window)) m.window = event.window; break;
      case "delta": case "reasoning":
        if (m.firstAt == null) m.firstAt = now;
        m.pieces = (m.pieces || 0) + 1;
        // estimativa ao vivo: cada pedaço do stream é perto de um token
        if (!m.usageSpeed && now - m.firstAt > 400) m.speed = m.pieces / ((now - m.firstAt) / 1000);
        break;
      case "usage":
        m.used = (event.promptTokens || 0) + (event.completionTokens || 0);
        if (m.firstAt != null && event.completionTokens > 0 && now - m.firstAt > 0) {
          m.speed = event.completionTokens / ((now - m.firstAt) / 1000); m.usageSpeed = true;
        }
        break;
      case "metrics":
        if (isNum(event.window)) m.window = event.window;
        if (isNum(event.contextTokens)) m.used = event.contextTokens;
        if (isNum(event.tokensPerSecond)) { m.speed = event.tokensPerSecond; m.usageSpeed = true; }
        break;
      case "done": case "error": m.generating = false; break;
    }
    renderMetrics();
    if (isOpen() && ["started", "done", "error"].includes(event.type)) refresh();
  }

  /* ---- Início ---- */
  // o mesmo nome do destino em todo lugar (a página fica no menu do usuário e na bandeja)
  const moreLink = panel.querySelector(".server-more");
  if (moreLink) moreLink.textContent = "Abrir o painel do servidor";
  let remembered = false;
  try { remembered = localStorage.getItem(storeKey) === "1"; } catch { /* sem armazenamento */ }
  setOpen(remembered && wide(), { remember: false });
  // o modelo escolhido muda a janela padrão do anel e a lente do painel (syncEnvironment troca o nome exibido)
  new MutationObserver(() => { renderMetrics(); if (isOpen() && snapshot) render(); })
    .observe(document.querySelector(".model-name"), { childList: true, characterData: true, subtree: true });
  renderMetrics();
  return { noteRunMetrics, setOpen, isOpen };
})();
function noteRunMetrics(run, event) { serverPanel.noteRunMetrics(run, event); }
