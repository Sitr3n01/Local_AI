"use strict";
/*
 * A bandeja do Windows (bandeja.html): a central do servidor local numa janela pequena perto
 * do relógio, como a bandeja do próprio servidor (cia-tray), no design do app.
 *
 * - Lê Api.serverSnapshot() (ServerView) a cada 2 s enquanto a janela está à vista, e a cada
 *   1 s durante uma ação. A janela abre pelo ícone (src/tray.rs) e fecha ao perder o foco.
 * - Diz o estado com as regras da bandeja do servidor: pronto, em uso, na fila, sem espaço,
 *   degradado, desligado, iniciando.
 * - Deixa escolher um modelo e carregar, trocar ou descarregar (Api.serverAction), iniciar e
 *   encerrar o servidor e abrir o Claude Desktop. Uma ação por vez; as que tiram o modelo de
 *   alguém esperam a fila esvaziar (o backend confere de novo, e também espera o app).
 * As regras de "cabe / não cabe" e dos recursos são as do monitor, as mesmas da barra lateral
 * da janela principal (servidor.js).
 */
(function () {
  const $ = selector => document.querySelector(selector);
  const isNum = value => typeof value === "number" && Number.isFinite(value);
  const one = value => isNum(value) ? value.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : "–";
  const whole = value => isNum(value) ? Math.round(value).toLocaleString("pt-BR") : "–";
  const GiB = 1024 ** 3;
  let snapshot = null;
  let failures = 0;
  let picked = null;      // o modelo escolhido na lista; vale até a janela fechar
  let action = null;      // { kind, model, startedAt }
  let actionError = null; // o erro da última ação, até a próxima
  let bootUntil = 0;      // depois de "Iniciar", o edge leva alguns segundos para responder
  let claude = null;      // o Claude Desktop visto pela bandeja do servidor
  let timer = null;
  let toastTimer = null;

  function el(tag, props, ...children) {
    const node = document.createElement(tag);
    if (props) for (const [key, value] of Object.entries(props)) {
      if (value == null) continue;
      if (key === "class") node.className = value;
      else if (key === "text") node.textContent = value;
      else node.setAttribute(key, value);
    }
    node.append(...children.filter(child => child != null));
    return node;
  }
  function toast(text) {
    const node = $("#tray-toast");
    node.textContent = text; node.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { node.hidden = true; }, 3800);
  }

  /* ---- Tema: o mesmo da janela principal (e acompanha a troca feita lá) ---- */
  const themeKey = "ia_sh_2.ahri-glass.v2";
  function applyTheme() {
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(themeKey) || "{}") || {}; } catch { /* sem armazenamento */ }
    document.documentElement.dataset.theme = saved.theme === "dark" ? "dark" : "light";
  }
  applyTheme();
  window.addEventListener("storage", event => { if (event.key === themeKey) applyTheme(); });

  /* ---- Leitura: só com a janela à vista ---- */
  function refresh() {
    Api.serverSnapshot().then(view => {
      failures = 0; snapshot = view;
      if (view && view.online) bootUntil = 0;
      render();
    }).catch(() => {
      failures += 1;
      if (failures >= 2) { snapshot = null; render(); }
    });
  }
  function refreshClaude(force) {
    if (claude && !force) return;
    Api.serverClaude().then(view => { claude = view; render(); }).catch(() => { claude = null; render(); });
  }
  function startPolling() {
    clearInterval(timer);
    refresh();
    timer = setInterval(refresh, action ? 1000 : 2000);
  }
  function stopPolling() { clearInterval(timer); timer = null; }
  function opened() { applyTheme(); refreshClaude(false); startPolling(); }
  // o ícone abre a janela (src/tray.rs manda "bandeja:aberta"); ela fecha ao perder o foco
  Api.on("bandeja:aberta", opened);
  window.addEventListener("focus", () => { if (!timer) opened(); });
  window.addEventListener("blur", () => {
    if (!Api.inTauri) return; // na prévia do navegador a janela não some
    stopPolling(); picked = null; hideStopConfirm();
  });
  document.addEventListener("keydown", event => {
    if (event.key !== "Escape") return;
    if (!$("#tray-stop-confirm").hidden) { hideStopConfirm(); $("#tray-stop").focus(); return; }
    Api.trayHide().catch(() => {});
  });

  /* ---- Veredicto e recursos (as regras do monitor) ---- */
  // "1024k" vira "1M"; os outros degraus (512k) ficam como estão
  const tierLabel = name => {
    const match = /^(\d+)k$/.exec(String(name || ""));
    const size = match ? Number(match[1]) : 0;
    return size >= 1024 && size % 1024 === 0 ? size / 1024 + "M" : name;
  };
  const nameOf = id => {
    if (!id) return "–";
    const model = snapshot && snapshot.models.find(m => m.id === id);
    return (model && model.name) || id;
  };
  const shortName = id => String(nameOf(id)).split(/\s[·|]\s/)[0];
  const reasons = {
    insufficient_commit_headroom: "sem folga de commit", insufficient_physical_memory: "sem RAM física suficiente",
    insufficient_vram_budget: "excede o orçamento de VRAM declarado", resource_profile_incomplete: "perfil de recursos incompleto",
    resource_measurement_required: "sem medição de recursos", artifact_missing: "o arquivo dos pesos não está no disco",
    artifact_size_mismatch: "o arquivo dos pesos tem tamanho diferente do implantado"
  };
  const capacityWords = {
    insufficient_physical_memory: "memória física insuficiente", insufficient_commit_headroom: "reserva de memória insuficiente",
    insufficient_vram_budget: "VRAM insuficiente", resource_profile_incomplete: "perfil de recursos incompleto",
    canary_resource_measurement_pending: "medição de recursos pendente no canário", resource_measurement_required: "medição de recursos obrigatória"
  };
  function fit(model) {
    const c = model.capacity || {};
    if (model.starting) return { tone: "active", tag: "Carregando", text: "" };
    if (model.active) return { tone: "active", tag: model.loadedTier ? "Carregado · " + tierLabel(model.loadedTier) : "Carregado", text: "" };
    const ram = isNum(c.physicalHeadroomGiB) && isNum(c.requiredPhysicalGiB) ? c.physicalHeadroomGiB - c.requiredPhysicalGiB : null;
    const commit = isNum(c.commitHeadroomGiB) && isNum(c.requiredCommitGiB) ? c.commitHeadroomGiB - c.requiredCommitGiB : null;
    const swap = c.reclaimable ? "Cabe na troca" : "Cabe agora";
    const admitted = model.available ? (model.reason === "canary_resource_measurement_pending" ? model.reason : "fits") : model.reason;
    switch (admitted) {
      case "fits": case "canary_resource_measurement_pending":
        if (ram !== null && (commit === null || ram <= commit)) return { tone: "ok", tag: "Cabe", text: swap + " · margem " + one(ram) + " GiB de RAM" };
        if (commit !== null) return { tone: "ok", tag: "Cabe", text: swap + " · margem " + one(commit) + " GiB de commit" };
        return { tone: "ok", tag: "Cabe", text: admitted === "fits" ? "" : "Admitido sem medição" };
      case "insufficient_physical_memory":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(ram === null ? null : -ram) + " GiB de RAM física" };
      case "insufficient_commit_headroom":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(commit === null ? null : -commit) + " GiB de commit" };
      case "insufficient_vram_budget":
        return { tone: "danger", tag: "Não cabe", text: "Não cabe na VRAM declarada" };
      default:
        return { tone: "danger", tag: String(model.reason || "").startsWith("artifact") ? "Indisponível" : "Não cabe", text: reasons[model.reason] || model.reason || "" };
    }
  }
  /** VRAM, RAM e commit agora e, para um modelo que não está carregado, o que ele somaria. */
  function resources(model) {
    const hw = snapshot && snapshot.hardware;
    if (!hw) return [];
    const c = (model && model.capacity) || {};
    const pending = model && !model.active && !model.starting;
    const loaded = snapshot.models.find(m => m.active);
    const list = [];
    if (isNum(hw.vramTotalMiB) && isNum(hw.vramUsedMiB)) {
      const total = hw.vramTotalMiB, used = hw.vramUsedMiB;
      let add = 0, note = "";
      if (pending && isNum(c.requiredVramGiB)) {
        const freed = loaded && isNum(hw.modelVramMiB) ? hw.modelVramMiB : 0;
        add = (c.requiredVramGiB - (c.reserveVramGiB || 0)) * 1024 - freed;
        const projected = used + add;
        note = projected <= total ? "Com o modelo: " + one(projected / 1024) + " de " + one(total / 1024) + " GiB" : "Com o modelo passa " + one((projected - total) / 1024) + " GiB e pagina pela PCIe";
      }
      list.push({ key: "vram", name: "VRAM", value: one(used / 1024) + " / " + one(total / 1024) + " GiB", fill: used / total, add: add / total, note });
    }
    if (isNum(hw.ramTotalBytes) && isNum(hw.ramUsedBytes)) {
      const total = hw.ramTotalBytes / GiB, used = hw.ramUsedBytes / GiB;
      const add = pending && isNum(c.requiredPhysicalGiB) ? Math.max(0, c.requiredPhysicalGiB - (c.reservePhysicalGiB || 0) - (c.reclaimablePhysicalGiB || 0)) : 0;
      list.push({ key: "ram", name: "RAM física", value: one(used) + " / " + one(total) + " GiB", fill: used / total, add: add / total, note: "" });
    }
    if (isNum(hw.commitLimitBytes) && isNum(hw.commitUsedBytes)) {
      const total = hw.commitLimitBytes / GiB, used = hw.commitUsedBytes / GiB;
      const add = pending && isNum(c.requiredCommitGiB) ? Math.max(0, c.requiredCommitGiB - (c.reserveCommitGiB || 0) - (c.reclaimableCommitGiB || 0)) : 0;
      list.push({ key: "commit", name: "Commit", value: one(used) + " / " + one(total) + " GiB", fill: used / total, add: add / total, note: "" });
    }
    return list;
  }

  /* ---- Estado (as regras da bandeja do servidor) ---- */
  const activity = {
    load: "Carregando o modelo", switch: "Trocando de modelo", unload: "Descarregando o modelo",
    start: "Iniciando o servidor", stop: "Encerrando o servidor",
    claudeOfficial: "Abrindo o Claude Desktop", claudeLocal: "Abrindo o Claude Local"
  };
  const seconds = since => Math.max(0, Math.round((performance.now() - since) / 1000));
  function phaseText() {
    if (action) return [activity[action.kind] || "Trabalhando", [action.model ? nameOf(action.model) : "", seconds(action.startedAt) + " s"].filter(Boolean).join(" · ")];
    if (!snapshot) return ["Conectando ao servidor", "Lendo o estado do servidor local."];
    if (!snapshot.online) return performance.now() < bootUntil ? ["Iniciando o servidor", "O roteador e o edge estão subindo."]
      : ["Servidor desligado", "O servidor local não está respondendo."];
    const health = snapshot.health;
    if (health && !health.upstreamReady) return ["Servidor degradado", "O edge responde, mas o roteador de modelos não."];
    if (health && !health.ready && health.capacityReason) return ["O modelo não cabe agora",
      "Motivo: " + (capacityWords[health.capacityReason] || health.capacityReason) + ". Feche programas que usam muita memória."];
    if (health && !health.ready) return ["Servidor não está pronto", "O edge ainda não aceita pedidos."];
    const live = snapshot.live;
    const active = snapshot.activeModel ? nameOf(snapshot.activeModel) + (snapshot.loadedTier ? " · contexto " + tierLabel(snapshot.loadedTier) : "") : null;
    switch (snapshot.phase) {
      case "maintenance": return ["Em manutenção", "O servidor está drenando e não aceita pedidos agora."];
      case "loading": {
        const starting = snapshot.models.find(m => m.starting);
        return ["Carregando", (starting ? nameOf(starting.id) : "Modelo") + (isNum(snapshot.loadProgress) ? " · " + whole(snapshot.loadProgress * 100) + "% na placa" : "")];
      }
      case "queued": return ["Na fila", snapshot.queue.queued + (snapshot.queue.queued === 1 ? " pedido esperando" : " pedidos esperando")];
      case "prompt": return ["Lendo o prompt", live ? nameOf(live.model) : active || ""];
      case "generating": return ["Gerando", [live ? nameOf(live.model) : active, live && isNum(live.tokensPerSecond) ? whole(live.tokensPerSecond) + " tok/s" : null].filter(Boolean).join(" · ")];
      case "busy": return ["Em uso", "A vaga está com " + (snapshot.queue.client || "outro app") + "."];
      default: return active ? ["Pronto", active + " carregado."]
        : ["Ocioso", "Nenhum modelo na memória. O primeiro pedido carrega o modelo sob demanda."];
    }
  }
  function pill() {
    if (action) return ["Ocupado", "active"];
    if (!snapshot) return ["Conectando", "muted"];
    if (!snapshot.online) return performance.now() < bootUntil ? ["Iniciando", "active"] : ["Desligado", "danger"];
    const health = snapshot.health;
    if (health && !health.upstreamReady) return ["Degradado", "danger"];
    if (health && !health.ready) return [health.capacityReason ? "Sem espaço" : "Indisponível", "danger"];
    if (snapshot.phase === "loading") return ["Carregando", "active"];
    if (snapshot.queue.queued > 0) return ["Na fila", "active"];
    if (snapshot.queue.active > 0 || ["prompt", "generating", "busy"].includes(snapshot.phase)) return ["Em uso", "active"];
    return snapshot.activeModel ? ["Pronto", "ready"] : ["Ocioso", "muted"];
  }

  /* ---- Ações ---- */
  function blockedBy() {
    if (action) return "Espere a ação em andamento terminar.";
    if (!snapshot || !snapshot.online) return "O servidor está desligado.";
    if (snapshot.queue && (snapshot.queue.active > 0 || snapshot.queue.queued > 0)) return "Há pedidos em andamento: espere a fila esvaziar.";
    if (snapshot.health && !snapshot.health.upstreamReady) return "O roteador de modelos não responde.";
    return "";
  }
  function modelActions(model) {
    const out = { primary: null, secondary: null, note: "" };
    if (!snapshot || !snapshot.online || !model) return out;
    const blocked = blockedBy();
    const loaded = snapshot.models.find(m => m.active);
    if (model.starting) { out.primary = { kind: "load", model: model.id, label: "Carregando…", disabled: true, filled: true }; return out; }
    if (model.active) {
      out.primary = { kind: "unload", model: model.id, label: "Descarregar", title: "Tirar o " + shortName(model.id) + " da memória", disabled: Boolean(blocked), filled: false };
      out.note = blocked;
      return out;
    }
    const verdict = fit(model);
    const fits = verdict.tone !== "danger";
    out.primary = { kind: loaded ? "switch" : "load", model: model.id, label: loaded ? "Trocar para este" : "Carregar",
      title: (loaded ? "Trocar o " + shortName(loaded.id) + " pelo " : "Carregar o ") + shortName(model.id), disabled: Boolean(blocked) || !fits, filled: true };
    if (loaded) out.secondary = { kind: "unload", model: loaded.id, label: "Descarregar", title: "Tirar o " + shortName(loaded.id) + " da memória", disabled: Boolean(blocked), filled: false };
    out.note = blocked || (fits ? "" : "Não cabe agora: " + verdict.text.charAt(0).toLowerCase() + verdict.text.slice(1) + ".");
    return out;
  }
  function successText(request, took) {
    const name = request.model ? shortName(request.model) : "";
    switch (request.kind) {
      case "load": return name + " carregado em " + took + " s.";
      case "switch": return "Trocado para " + name + " em " + took + " s.";
      case "unload": return name + " saiu da memória.";
      case "start": return "Servidor iniciando: o edge responde em alguns segundos.";
      case "stop": return "Servidor encerrado.";
      case "claudeLocal": return "Claude Local aberto.";
      default: return "Claude Desktop aberto.";
    }
  }
  function runAction(request) {
    if (action) return;
    action = { ...request, startedAt: performance.now() };
    actionError = null;
    hideStopConfirm();
    startPolling(); render();
    Api.serverAction(request).then(() => {
      if (request.kind === "start") bootUntil = performance.now() + 60000;
      toast(successText(request, seconds(action.startedAt)));
    }).catch(error => {
      actionError = typeof error === "string" ? error : (error && error.message) || "A ação do servidor falhou.";
    }).finally(() => {
      action = null;
      if (timer) startPolling(); else refresh();
      if (request.kind === "claudeOfficial" || request.kind === "claudeLocal") refreshClaude(true);
    });
  }

  /* ---- Desenho ---- */
  function lens() {
    if (!snapshot || !snapshot.online) return null;
    const known = id => id && snapshot.models.some(m => m.id === id);
    const starting = snapshot.models.find(m => m.starting);
    if (starting) return starting.id;
    if (action && known(action.model)) return action.model;
    if (known(picked)) return picked;
    if (known(snapshot.activeModel)) return snapshot.activeModel;
    if (known(snapshot.publicModel)) return snapshot.publicModel;
    return snapshot.models[0] ? snapshot.models[0].id : null;
  }
  function renderHero() {
    const [phase, detail] = phaseText();
    const phaseNode = $("#tray-phase");
    if (phaseNode.textContent !== phase) { phaseNode.textContent = phase; phaseNode.classList.remove("is-new"); void phaseNode.offsetWidth; phaseNode.classList.add("is-new"); }
    $("#tray-detail").textContent = detail;
    const [pillText, tone] = pill();
    $("#tray-status-text").textContent = pillText;
    $("#tray-status").dataset.tone = tone;
    const environment = snapshot && snapshot.health && snapshot.health.environment;
    $("#tray-env").hidden = !environment;
    $("#tray-env").textContent = environment ? environment.toUpperCase() : "";
    const load = $("#tray-load");
    const measured = Boolean(snapshot && snapshot.phase === "loading" && isNum(snapshot.loadProgress));
    load.hidden = !(measured || action || (snapshot && !snapshot.online && performance.now() < bootUntil));
    load.dataset.indeterminate = String(!measured);
    $("#tray-load-fill").style.width = measured ? (snapshot.loadProgress * 100).toFixed(1) + "%" : "";
    const queue = snapshot && snapshot.online && !action ? snapshot.queue : null;
    const chips = [];
    if (queue && queue.active > 0) chips.push(el("li", { class: "server-tag", "data-tone": "active", text: queue.active === 1 ? "1 pedido em andamento" : queue.active + " pedidos em andamento" }));
    if (queue && queue.queued > 0) chips.push(el("li", { class: "server-tag", text: queue.queued + " na fila" }));
    $("#tray-chips").replaceChildren(...chips);
    $("#tray-chips").hidden = !chips.length;
    $("#tray-notice").textContent = actionError || "";
    $("#tray-notice").hidden = !actionError;
    $("#tray-start").hidden = !snapshot || snapshot.online || Boolean(action) || performance.now() < bootUntil;
  }
  function renderModels(focus) {
    const list = $("#tray-models");
    $("#tray-models-count").textContent = snapshot.models.length + (snapshot.models.length === 1 ? " disponível" : " disponíveis");
    const hadFocus = list.contains(document.activeElement) ? document.activeElement.dataset.model : null;
    list.replaceChildren(...snapshot.models.map(model => {
      const verdict = fit(model);
      const row = el("button", { type: "button", class: "server-model", "aria-pressed": String(model.id === focus), "data-model": model.id },
        el("span", { class: "server-model__radio", "aria-hidden": "true" }),
        el("span", { class: "server-model__body" },
          el("span", { class: "server-model__top" }, el("span", { class: "server-model__name", text: model.name || model.id }),
            el("span", { class: "server-tag", "data-tone": verdict.tone, text: verdict.tag })),
          verdict.text ? el("span", { class: "server-model__note", text: verdict.text }) : null));
      row.addEventListener("click", () => { picked = model.id; render(); });
      return el("li", null, row);
    }));
    if (hadFocus) { const again = list.querySelector('[data-model="' + CSS.escape(hadFocus) + '"]'); if (again) again.focus(); }
  }
  function setButton(button, spec) {
    button.hidden = !spec;
    if (!spec) return;
    button.textContent = spec.label;
    button.title = spec.title || "";
    button.disabled = spec.disabled;
    button.classList.toggle("pg-btn--filled", Boolean(spec.filled));
    button.onclick = () => runAction({ kind: spec.kind, model: spec.model });
  }
  function renderActions(model) {
    const plan = modelActions(model);
    $("#tray-actions").hidden = !plan.primary;
    setButton($("#tray-primary"), plan.primary);
    setButton($("#tray-secondary"), plan.secondary);
    $("#tray-action-note").textContent = plan.note;
    $("#tray-action-note").hidden = !plan.note;
  }
  /** Atualiza as barras no lugar: a largura desliza em vez de pular a cada leitura. */
  function renderMachine(model) {
    const bars = $("#tray-bars");
    const list = resources(model);
    if (!snapshot.hardware) bars.replaceChildren(el("p", { class: "server-bar__note", text: "Sem o monitor do servidor: a máquina não está sendo medida agora." }));
    else {
      const existing = new Map([...bars.querySelectorAll(".server-bar[data-key]")].map(node => [node.dataset.key, node]));
      bars.replaceChildren(...list.map(r => {
        let node = existing.get(r.key);
        if (!node) {
          node = el("div", { class: "server-bar", "data-key": r.key },
            el("div", { class: "server-bar__head" }, el("span", { class: "server-bar__name" }), el("span", { class: "server-bar__value" })),
            el("div", { class: "server-meter", role: "img" }, el("span", { class: "server-meter__fill" }), el("span", { class: "server-meter__add" })),
            el("p", { class: "server-bar__note" }));
        }
        const clamp = part => Math.max(0, Math.min(1, part || 0));
        const start = clamp(r.fill);
        node.querySelector(".server-bar__name").textContent = r.name;
        node.querySelector(".server-bar__value").textContent = r.value;
        const meter = node.querySelector(".server-meter");
        meter.setAttribute("aria-label", r.name + ": " + r.value);
        meter.querySelector(".server-meter__fill").style.width = (start * 100).toFixed(1) + "%";
        const add = meter.querySelector(".server-meter__add");
        add.style.left = (start * 100).toFixed(1) + "%";
        add.style.width = r.add > 0 ? ((clamp(r.fill + r.add) - start) * 100).toFixed(1) + "%" : "0%";
        if (r.add > 0 && r.fill + r.add > 1) meter.dataset.over = "true"; else delete meter.dataset.over;
        const note = node.querySelector(".server-bar__note");
        note.textContent = r.note; note.hidden = !r.note;
        return node;
      }));
    }
    $("#tray-lens").textContent = model && !model.active ? "com o " + shortName(model.id) : "";
    const hw = snapshot.hardware || {};
    const last = snapshot.live || snapshot.lastRequest;
    const sensors = [
      ["GPU", isNum(hw.gpuUtil) ? whole(hw.gpuUtil) + "%" : "–"],
      ["Temp.", isNum(hw.gpuTempC) ? whole(hw.gpuTempC) + " °C" : "–"],
      ["Energia", isNum(hw.powerW) ? whole(hw.powerW) + " W" : "–"],
      ["Veloc.", last && isNum(last.tokensPerSecond) ? whole(last.tokensPerSecond) + " tok/s" : "–"]
    ];
    $("#tray-sensors").replaceChildren(...sensors.map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value }))));
  }
  function renderClaude() {
    const section = $("#tray-claude");
    section.hidden = !claude || !claude.known;
    if (section.hidden) return;
    const ready = snapshot && snapshot.online && (!snapshot.health || snapshot.health.ready);
    $("#tray-claude-official").disabled = Boolean(action) || !claude.available;
    $("#tray-claude-local").disabled = Boolean(action) || !claude.available || !claude.gatewayOk || !ready;
    $("#tray-claude-note").textContent = !claude.available ? "Claude Desktop não encontrado neste computador."
      : !claude.gatewayOk ? "A conta Anthropic está disponível; o gateway local não." + (claude.detail ? " " + claude.detail : "")
      : !ready ? "O Claude Local precisa do servidor pronto."
      : "A conta Anthropic, ou os modelos deste servidor pelo gateway local.";
  }
  function render() {
    renderHero();
    const online = Boolean(snapshot && snapshot.online);
    $("#tray-models-section").hidden = !online;
    $("#tray-machine-section").hidden = !online && !(snapshot && snapshot.hardware);
    $("#tray-stop").hidden = !online;
    $("#tray-stop").disabled = Boolean(action);
    if (!online) hideStopConfirm();
    renderClaude();
    if (!snapshot) return;
    const focus = lens();
    const model = focus && snapshot.models.find(m => m.id === focus);
    if (online) { renderModels(focus); renderActions(model); }
    if (snapshot.hardware || online) renderMachine(model);
  }

  /* ---- Rodapé: abrir o app, o painel completo, encerrar com confirmação ---- */
  function hideStopConfirm() { $("#tray-stop-confirm").hidden = true; }
  $("#tray-open-app").addEventListener("click", () => Api.trayOpen(null).catch(() => {}));
  $("#tray-open-panel").addEventListener("click", () => Api.trayOpen("servidor").catch(() => {}));
  $("#tray-stop").addEventListener("click", () => {
    const busy = snapshot && snapshot.queue ? snapshot.queue.active + snapshot.queue.queued : 0;
    $("#tray-stop-text").textContent = busy > 0
      ? "Encerrar o servidor? " + (busy === 1 ? "Interrompe 1 pedido em andamento." : "Interrompe " + busy + " pedidos em andamento.")
      : "Encerrar o servidor? O modelo sai da memória e outros apps perdem o acesso.";
    $("#tray-stop-confirm").hidden = false;
    $("#tray-stop-cancel").focus();
  });
  $("#tray-stop-cancel").addEventListener("click", () => { hideStopConfirm(); $("#tray-stop").focus(); });
  $("#tray-stop-ok").addEventListener("click", () => runAction({ kind: "stop" }));
  $("#tray-start").addEventListener("click", () => runAction({ kind: "start" }));
  $("#tray-claude-official").addEventListener("click", () => runAction({ kind: "claudeOfficial" }));
  $("#tray-claude-local").addEventListener("click", () => runAction({ kind: "claudeLocal" }));

  // fora do Tauri (prévia no navegador) a página já está à vista
  if (!Api.inTauri) opened();
  render();
})();
