"use strict";
/*
 * Painel do servidor (direita) e indicadores do compositor (velocidade e anel de contexto).
 *
 * O painel lê Api.serverSnapshot() (ServerView, ver api.js) a cada 2 s enquanto está aberto.
 * Como o monitor do servidor, ele descreve um modelo por vez, a "lente": o que está carregando,
 * senão o escolhido no painel, senão o do compositor, senão o carregado, senão o público.
 * O veredicto "cabe / não cabe" segue as mesmas regras do monitor (domain.js, fit).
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
  const isNum = value => typeof value === "number" && Number.isFinite(value);
  const one = value => isNum(value) ? value.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : "–";
  const whole = value => isNum(value) ? Math.round(value).toLocaleString("pt-BR") : "–";
  const GiB = 1024 ** 3;
  let snapshot = null;
  let pickedModel = null; // escolhido na lista do painel; vale até fechar o painel
  let pollTimer = null;
  let failures = 0;

  function el(tag, props, ...children) {
    const node = document.createElement(tag);
    if (props) for (const [key, value] of Object.entries(props)) {
      if (value == null) continue;
      if (key === "class") node.className = value;
      else if (key === "text") node.textContent = value;
      // Pelo CSSOM: a CSP do app (style-src 'self') barra o atributo style posto com setAttribute.
      else if (key === "style") node.style.cssText = value;
      else node.setAttribute(key, value);
    }
    node.append(...children.filter(child => child != null));
    return node;
  }
  /** Tokens no formato dos degraus: 65536 → "64k", 1048576 → "1M". */
  function tokens(value) {
    if (!isNum(value)) return "–";
    if (value < 1000) return String(Math.round(value));
    if (value < 1048576) return (value / 1024).toLocaleString("pt-BR", { maximumFractionDigits: value < 10240 ? 1 : 0 }) + "k";
    return (value / 1048576).toLocaleString("pt-BR", { maximumFractionDigits: 1 }) + "M";
  }
  function nameOfView(id, view) {
    return nameOf(id, view);
  }
  function nameOf(id, view = snapshot) {
    if (!id) return "–";
    const fromServer = view && view.models.find(m => m.id === id);
    const fromList = typeof allModels !== "undefined" && allModels.find(m => m.id === id);
    return (fromServer && fromServer.name) || (fromList && fromList.name) || id;
  }

  /* ---- Abrir e fechar ---- */
  function setOpen(open, { remember = true, focus = false } = {}) {
    app.classList.toggle("server-open", open);
    scrim.hidden = !open || wide();
    openButton.setAttribute("aria-expanded", String(open));
    if (remember && wide()) { try { localStorage.setItem(storeKey, open ? "1" : "0"); } catch { /* sem armazenamento */ } }
    clearInterval(pollTimer); pollTimer = null;
    if (open) { refresh(); pollTimer = setInterval(refresh, 2000); }
    else pickedModel = null;
    if (focus) (open ? closeButton : openButton).focus();
  }
  const isOpen = () => app.classList.contains("server-open");
  openButton.addEventListener("click", () => setOpen(true, { focus: true }));
  closeButton.addEventListener("click", () => setOpen(false, { focus: true }));
  scrim.addEventListener("click", () => setOpen(false));
  // ao estreitar a janela com o painel aberto, ele vira gaveta e ganha o fundo que fecha
  matchMedia("(min-width: 1101px)").addEventListener("change", () => { scrim.hidden = !isOpen() || wide(); });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && isOpen() && !wide() && !document.querySelector(":popover-open")) setOpen(false, { focus: true });
  });

  function refresh() {
    Api.serverSnapshot().then(view => { failures = 0; snapshot = view; render(); }).catch(() => {
      failures += 1;
      if (failures >= 2) { snapshot = null; render(); }
    });
  }

  /* ---- Lente e veredicto (mesmas regras do monitor) ---- */
  function lens() {
    if (!snapshot || !snapshot.online) return null;
    const known = id => id && snapshot.models.some(m => m.id === id);
    const starting = snapshot.models.find(m => m.starting);
    if (starting) return { id: starting.id, why: "carregando" };
    if (known(pickedModel)) return { id: pickedModel, why: "escolhido aqui" };
    const composer = typeof selectedModel === "function" && selectedModel();
    if (composer && known(composer.id)) return { id: composer.id, why: composer.id === snapshot.activeModel ? "carregado" : "no compositor" };
    if (known(snapshot.activeModel)) return { id: snapshot.activeModel, why: "carregado" };
    if (known(snapshot.publicModel)) return { id: snapshot.publicModel, why: "público" };
    return null;
  }
  const reasons = {
    insufficient_commit_headroom: "sem folga de commit", insufficient_physical_memory: "sem RAM física suficiente",
    insufficient_vram_budget: "excede o orçamento de VRAM declarado", resource_profile_incomplete: "perfil de recursos incompleto",
    resource_measurement_required: "sem medição de recursos", artifact_missing: "o arquivo dos pesos não está no disco",
    artifact_size_mismatch: "o arquivo dos pesos tem tamanho diferente do implantado"
  };
  function fit(model) {
    const c = model.capacity || {};
    if (model.starting) return { tone: "active", tag: "Carregando", text: "Carregando", detail: "" };
    if (model.active) return { tone: "active", tag: model.loadedTier ? "Carregado · " + tierLabel(model.loadedTier) : "Carregado", text: "Carregado", detail: "" };
    const ram = isNum(c.physicalHeadroomGiB) && isNum(c.requiredPhysicalGiB) ? c.physicalHeadroomGiB - c.requiredPhysicalGiB : null;
    const commit = isNum(c.commitHeadroomGiB) && isNum(c.requiredCommitGiB) ? c.commitHeadroomGiB - c.requiredCommitGiB : null;
    const swap = c.reclaimable ? "Cabe na troca" : "Cabe agora";
    const admitted = model.available ? (model.reason === "canary_resource_measurement_pending" ? model.reason : "fits") : model.reason;
    switch (admitted) {
      case "fits": case "canary_resource_measurement_pending":
        if (ram !== null && (commit === null || ram <= commit)) return { tone: "ok", tag: "Cabe", text: swap + " · margem " + one(ram) + " GiB de RAM", detail: "" };
        if (commit !== null) return { tone: "ok", tag: "Cabe", text: swap + " · margem " + one(commit) + " GiB de commit", detail: "" };
        return { tone: "ok", tag: "Cabe", text: admitted === "fits" ? "Cabe" : "Admitido sem medição", detail: "" };
      case "insufficient_physical_memory":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(ram === null ? null : -ram) + " GiB de RAM física",
          detail: "pede " + one(c.requiredPhysicalGiB) + " GiB · há " + one(c.physicalHeadroomGiB) + " livres" + (c.reclaimable ? ", já contando o que o modelo carregado devolve" : "") };
      case "insufficient_commit_headroom":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(commit === null ? null : -commit) + " GiB de commit",
          detail: "pede " + one(c.requiredCommitGiB) + " GiB · folga " + one(c.commitHeadroomGiB) + " GiB" };
      case "insufficient_vram_budget":
        return { tone: "danger", tag: "Não cabe", text: "Não cabe na VRAM declarada",
          detail: "pede " + one(c.requiredVramGiB) + " de " + one(c.deviceVramGiB) + " GiB: é o perfil, não o momento" };
      default: {
        const unavailable = String(model.reason || "").startsWith("artifact");
        return { tone: "danger", tag: unavailable ? "Indisponível" : "Não cabe", text: reasons[model.reason] || model.reason || "Indisponível", detail: "" };
      }
    }
  }
  // "1024k" vira "1M" (tierDisplay vem do perfis.js, carregado antes)
  const tierLabel = name => tierDisplay(name);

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
  /**
   * Os recursos da máquina para o modelo `model` (a lente), como o monitor os mostra: o uso de
   * agora e, para um modelo que não está carregado, o que ele somaria. Partes de 0 a 1 do total.
   */
  function resources(view, model) {
    const hw = view && view.hardware;
    if (!hw) return [];
    const c = (model && model.capacity) || {};
    const pending = model && !model.active && !model.starting;
    const loaded = view.models.find(m => m.active);
    const list = [];
    if (isNum(hw.vramTotalMiB) && isNum(hw.vramUsedMiB)) {
      const total = hw.vramTotalMiB, used = hw.vramUsedMiB;
      let add = 0, note = hw.gpuName || "";
      if (pending && isNum(c.requiredVramGiB)) {
        // o que os outros programas ocupam agora, mais o que o modelo pede
        const freed = loaded && isNum(hw.modelVramMiB) ? hw.modelVramMiB : 0;
        add = (c.requiredVramGiB - (c.reserveVramGiB || 0)) * 1024 - freed;
        const projected = used + add;
        note = projected <= total ? "Com o modelo: " + one(projected / 1024) + " de " + one(total / 1024) + " GiB"
          : "Com o modelo passa " + one((projected - total) / 1024) + " GiB: o driver pagina pela PCIe e a leitura do prompt fica mais lenta";
      } else if (model && model.active && isNum(hw.modelVramMiB)) note = "O modelo ocupa " + one(hw.modelVramMiB / 1024) + " GiB";
      list.push({ key: "vram", name: "VRAM", amount: one(used / 1024), of: one(total / 1024), unit: "GiB", fill: used / total, add: add / total, note });
    }
    if (isNum(hw.ramTotalBytes) && isNum(hw.ramUsedBytes)) {
      const total = hw.ramTotalBytes / GiB, used = hw.ramUsedBytes / GiB;
      let add = 0, note = "";
      if (pending && isNum(c.requiredPhysicalGiB)) {
        add = Math.max(0, c.requiredPhysicalGiB - (c.reservePhysicalGiB || 0) - (c.reclaimablePhysicalGiB || 0));
        note = "O modelo pede " + one(c.requiredPhysicalGiB) + " GiB" + (isNum(c.physicalHeadroomGiB) ? " · há " + one(c.physicalHeadroomGiB) + " livres" : "");
      }
      list.push({ key: "ram", name: "RAM física", amount: one(used), of: one(total), unit: "GiB", fill: used / total, add: add / total, note });
    }
    if (isNum(hw.commitLimitBytes) && isNum(hw.commitUsedBytes)) {
      const total = hw.commitLimitBytes / GiB, used = hw.commitUsedBytes / GiB;
      let add = 0, note = "";
      if (pending && isNum(c.requiredCommitGiB)) {
        add = Math.max(0, c.requiredCommitGiB - (c.reserveCommitGiB || 0) - (c.reclaimableCommitGiB || 0));
        note = "O modelo pede " + one(c.requiredCommitGiB) + " GiB" + (isNum(c.commitHeadroomGiB) ? " · folga " + one(c.commitHeadroomGiB) + " GiB" : "");
      }
      list.push({ key: "commit", name: "Commit", amount: one(used), of: one(total), unit: "GiB", fill: used / total, add: add / total, note });
    }
    if (isNum(hw.gpuUtil)) list.push({ key: "gpu", name: "GPU", amount: whole(hw.gpuUtil), of: null, unit: "%", fill: hw.gpuUtil / 100, add: 0, note: hw.gpuName || "" });
    if (isNum(hw.cpuUtil)) list.push({ key: "cpu", name: "CPU", amount: whole(hw.cpuUtil), of: null, unit: "%", fill: hw.cpuUtil / 100, add: 0, note: hw.cpuName || "" });
    return list;
  }
  const amountText = r => r.of ? r.amount + " / " + r.of + " " + r.unit : r.amount + r.unit;
  function renderBars(model) {
    const bars = document.querySelector("#server-bars");
    // sem o monitor, o edge só informa a VRAM: as outras barras somem e o rodapé explica
    if (!snapshot.hardware) { bars.replaceChildren(el("p", { class: "server-bar__note", text: "Sem o monitor do servidor: a máquina não está sendo medida agora." })); return; }
    bars.replaceChildren(...resources(snapshot, model).map(r => bar(r.name, amountText(r), r.fill, r.add, r.key === "gpu" ? "" : r.note)));
  }
  /** O estado do servidor em título e detalhe. */
  function phaseText(view = snapshot) {
    const snapshot = view; // a frase vale para o painel e para a página completa
    const nameOf = id => nameOfView(id, view);
    if (!snapshot) return ["Sem resposta", "O app não conseguiu ler o estado do servidor."];
    if (!snapshot.online) return ["Servidor desligado", "Inicie o servidor pela bandeja para conversar."];
    const live = snapshot.live;
    const active = snapshot.activeModel ? nameOf(snapshot.activeModel) + (snapshot.loadedTier ? " · contexto " + tierLabel(snapshot.loadedTier) : "") : null;
    switch (snapshot.phase) {
      case "maintenance": return ["Em manutenção", "O servidor está drenando e não aceita pedidos agora."];
      case "loading": {
        const starting = snapshot.models.find(m => m.starting);
        const part = isNum(snapshot.loadProgress) ? " · " + whole(snapshot.loadProgress * 100) + "% na placa" : "";
        return ["Carregando", (starting ? nameOf(starting.id) : "Modelo") + part];
      }
      case "queued": return ["Na fila", snapshot.queue.queued + (snapshot.queue.queued === 1 ? " pedido esperando" : " pedidos esperando") + (snapshot.queue.client ? " · a vaga está com " + snapshot.queue.client : "")];
      case "prompt": return ["Lendo o prompt", live ? nameOf(live.model) : active || ""];
      case "generating": return ["Gerando", [live ? nameOf(live.model) : active, live && isNum(live.tokensPerSecond) ? whole(live.tokensPerSecond) + " tok/s" : null,
        live && isNum(live.outputTokens) ? whole(live.outputTokens) + (isNum(live.maxOutputTokens) ? " de " + whole(live.maxOutputTokens) : "") + " tokens" : null].filter(Boolean).join(" · ")];
      case "busy": return ["Ocupado", "A vaga está com " + (snapshot.queue.client || "outro app") + "."];
      default: return ["Ocioso", active ? active + " carregado." : "Nenhum modelo carregado" + (snapshot.publicModel ? " · o " + nameOf(snapshot.publicModel) + " carrega no primeiro pedido." : ".")];
    }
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
      sensor("Velocidade", isNum(speed) ? whole(speed) + " tok/s" : "–"),
      sensor("Contexto", used !== null ? tokens(used) + (span ? " de " + tokens(span) : "") : "–")
    ];
    if (isNum(hw.gpuTempC)) list.push(sensor("Temperatura", whole(hw.gpuTempC) + " °C"));
    if (isNum(hw.powerW)) list.push(sensor("Energia", whole(hw.powerW) + " W"));
    if (isNum(hw.vramSharedMiB)) list.push(sensor("Compartilhada", one(hw.vramSharedMiB / 1024) + " GiB"));
    if (isNum(hw.diskBytesPerSecond)) list.push(sensor("Disco", hw.diskBytesPerSecond >= 1048576 ? one(hw.diskBytesPerSecond / 1048576) + " MB/s" : whole(hw.diskBytesPerSecond / 1024) + " KB/s"));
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
        title: "Ver os recursos para este modelo" },
        el("span", { class: "server-model__top" }, el("span", { class: "server-model__name", text: model.name || model.id }),
          el("span", { class: "server-tag", "data-tone": verdict.tone, text: verdict.tag })),
        verdict.text && verdict.text !== verdict.tag && verdict.text !== "Carregado" ? el("span", { class: "server-model__note", text: verdict.detail ? verdict.text + " · " + verdict.detail : verdict.text }) : null);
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
    const name = nameOfView(id, snapshot);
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
    const name = nameOfView(id, snapshot);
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
    document.querySelector("#server-lens").textContent = model ? "para o " + (model.name || model.id) + " (" + focus.why + ")" : "";
    const fitLine = document.querySelector("#server-fit");
    fitLine.hidden = !model;
    if (model) {
      const verdict = fit(model);
      const tag = document.querySelector("#server-fit-tag");
      tag.textContent = verdict.tag; tag.dataset.tone = verdict.tone;
      document.querySelector("#server-fit-text").textContent = verdict.text === verdict.tag || verdict.text === "Carregado" ? "" : verdict.text;
    }
    renderBars(model);
    renderSensors();
    const advice = snapshot.advisories || [];
    document.querySelector("#server-advice").hidden = !advice.length;
    document.querySelector("#server-advice-list").replaceChildren(...advice.map(item =>
      el("li", null, el("strong", { text: item.title }), item.detail ? el("span", { text: item.detail }) : null)));
    renderModels(focus);
    foot.textContent = snapshot.monitor ? "Dados do monitor do servidor e do edge · a cada 2 s." : "Só os dados do edge: o monitor do servidor não respondeu.";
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
    const counts = span ? tokens(used || 0) + " / " + tokens(span) + " tokens usados" : "";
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
      node.textContent = speed === null ? "" : whole(speed) + " tok/s";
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
  let remembered = false;
  try { remembered = localStorage.getItem(storeKey) === "1"; } catch { /* sem armazenamento */ }
  setOpen(remembered && wide(), { remember: false });
  // o modelo escolhido muda a janela padrão do anel e a lente do painel (syncEnvironment troca o nome exibido)
  new MutationObserver(() => { renderMetrics(); if (isOpen() && snapshot) render(); })
    .observe(document.querySelector(".model-name"), { childList: true, characterData: true, subtree: true });
  renderMetrics();
  return {
    noteRunMetrics, setOpen, isOpen,
    /** Peças comuns com a página completa do servidor (servidor-pagina.js). */
    util: { el, isNum, one, whole, tokens, tierLabel, fit, resources, amountText, bar, phaseText, nameOf, currentMetrics, defaultWindow }
  };
})();
function noteRunMetrics(run, event) { serverPanel.noteRunMetrics(run, event); }
