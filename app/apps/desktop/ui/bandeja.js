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
 * Formatos, nomes, "cabe / não cabe" e recursos são os do monitor, os mesmos do painel lateral
 * da janela principal (servidor-comum.js).
 *
 * Confirmação (decisão do dono, 10/12): só "Encerrar" confirma, porque derruba o servidor para
 * todos os apps. Carregar, trocar e descarregar não confirmam: são baratos e reversíveis.
 */
(function () {
  const $ = selector => document.querySelector(selector);
  const { el, isNum, whole, formatSpeed, fit, resources, modelName } = ServidorComum;
  let snapshot = null;
  let failures = 0;
  let failed = false;     // a leitura falhou duas vezes seguidas: "O servidor não respondeu", e não "Conectando"
  let picked = null;      // o modelo escolhido na lista; vale até a janela fechar
  let action = null;      // { kind, model, startedAt }
  let notice = null;      // { text, unseen }: o resultado da última ação que merece uma linha (erro, ou terminou com a janela fechada)
  let bootUntil = 0;      // depois de "Iniciar", o edge leva alguns segundos para responder
  let claude = null;      // o Claude Desktop visto pela bandeja do servidor
  let timer = null;
  let toastTimer = null;

  function toast(text) {
    const node = $("#tray-toast");
    node.textContent = text; node.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { node.hidden = true; }, 3800);
  }

  /* ---- Tema: o mesmo da janela principal (e acompanha a troca feita lá) ---- */
  const themeKey = "ia_sh_2.ahri-glass.v2";
  const systemDark = matchMedia("(prefers-color-scheme: dark)");
  function applyTheme() {
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem(themeKey) || "{}") || {}; } catch { /* sem armazenamento */ }
    // light, dark ou system (segue o Windows, ao vivo)
    const dark = saved.theme === "dark" || (saved.theme === "system" && systemDark.matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }
  applyTheme();
  systemDark.addEventListener("change", applyTheme);
  // "Reduzir movimento" é do app (as configurações); a bandeja lê a mesma escolha
  function applyMotion() {
    Api.settingsGet().then(s => { document.documentElement.dataset.reduceMotion = String(Boolean(s && s.reduceMotion)); }).catch(() => {});
  }
  applyMotion();
  window.addEventListener("storage", event => { if (event.key === themeKey) applyTheme(); });

  /* ---- Leitura: só com a janela à vista ---- */
  function refresh() {
    Api.serverSnapshot().then(view => {
      failures = 0; failed = false; snapshot = view;
      if (view && view.online) bootUntil = 0;
      render();
    }).catch(() => {
      failures += 1;
      if (failures >= 2) { snapshot = null; failed = true; render(); }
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
  function opened() {
    applyTheme(); applyMotion(); refreshClaude(false);
    // o que sobrou da visita anterior não vale: o aviso de uma ação que terminou com a janela
    // fechada aparece agora, uma vez; o resto (toast, erro antigo) some
    $("#tray-toast").hidden = true;
    if (notice && notice.unseen) notice.unseen = false; else notice = null;
    startPolling();
  }
  // o ícone abre a janela (src/tray.rs manda "bandeja:aberta"); ela fecha ao perder o foco
  Api.on("bandeja:aberta", opened);
  window.addEventListener("focus", () => { if (!timer) opened(); });
  window.addEventListener("blur", () => {
    if (!Api.inTauri) return; // na prévia do navegador a janela não some
    stopPolling(); picked = null; hideStopConfirm();
    if (notice && !notice.unseen) notice = null;
  });
  document.addEventListener("keydown", event => {
    if (event.key !== "Escape") return;
    if (!$("#tray-stop-confirm").hidden) { hideStopConfirm(); $("#tray-stop").focus(); return; }
    Api.trayHide().catch(() => {});
  });

  /* ---- Veredicto e recursos (as regras do monitor) ---- */
  // os motivos são os mesmos do painel (servidor-comum.js)
  /* ---- Estado (as regras da bandeja do servidor) ---- */
  const activity = {
    load: "Carregando o modelo", switch: "Trocando de modelo", unload: "Descarregando o modelo",
    start: "Iniciando o servidor", stop: "Encerrando o servidor",
    claudeOfficial: "Abrindo o Claude Desktop", claudeLocal: "Abrindo o Claude Local"
  };
  const seconds = since => Math.max(0, Math.round((performance.now() - since) / 1000));
  function phaseText() {
    if (action) return [activity[action.kind] || "Trabalhando", [action.model ? modelName(snapshot, action.model) : "", seconds(action.startedAt) + " s"].filter(Boolean).join(" · ")];
    if (!snapshot) return failed ? ["O servidor não respondeu.", "Não foi possível ler o estado do servidor local."] : ["Conectando ao servidor", "Lendo o estado do servidor local."];
    if (!snapshot.online) return performance.now() < bootUntil ? ["Iniciando o servidor", "O servidor está subindo."]
      : ["Servidor desligado", "O servidor local não está respondendo."];
    const health = snapshot.health;
    if (health && !health.upstreamReady) return ["Servidor degradado", "O servidor responde, mas o roteador de modelos não."];
    if (health && !health.ready && health.capacityReason) return ["O modelo não cabe agora",
      "Motivo: " + (ServidorComum.reasons[health.capacityReason] || "motivo desconhecido") + ". Feche programas que usam muita memória."];
    if (health && !health.ready) return ["Servidor não está pronto", "O servidor ainda não aceita pedidos."];
    return ServidorComum.phaseText(snapshot, { tray: true });
  }
  function pill() {
    if (action) return ["Ocupado", "active"];
    if (!snapshot) return failed ? ["Sem resposta", "danger"] : ["Conectando", "muted"];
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
      out.primary = { kind: "unload", model: model.id, label: "Descarregar", title: "Tirar o " + modelName(snapshot, model.id) + " da memória", disabled: Boolean(blocked), filled: false };
      out.note = blocked;
      return out;
    }
    const verdict = fit(model);
    const fits = verdict.tone !== "danger";
    out.primary = { kind: loaded ? "switch" : "load", model: model.id, label: loaded ? "Trocar para este" : "Carregar",
      title: (loaded ? "Trocar o " + modelName(snapshot, loaded.id) + " pelo " : "Carregar o ") + modelName(snapshot, model.id), disabled: Boolean(blocked) || !fits, filled: true };
    if (loaded) out.secondary = { kind: "unload", model: loaded.id, label: "Descarregar", title: "Tirar o " + modelName(snapshot, loaded.id) + " da memória", disabled: Boolean(blocked), filled: false };
    out.note = blocked || (fits ? "" : "Não cabe agora" + (verdict.text ? ": " + verdict.text.charAt(0).toLowerCase() + verdict.text.slice(1) : "") + ".");
    return out;
  }
  function successText(request, took) {
    const name = request.model ? modelName(snapshot, request.model) : "";
    switch (request.kind) {
      case "load": return name + " carregado em " + took + " s.";
      case "switch": return "Trocado para " + name + " em " + took + " s.";
      case "unload": return name + " saiu da memória.";
      case "start": return "Servidor iniciando: ele responde em alguns segundos.";
      case "stop": return "Servidor encerrado.";
      case "claudeLocal": return "Claude Local aberto.";
      default: return "Claude Desktop aberto.";
    }
  }
  // a janela só fica à vista enquanto a leitura periódica roda (a bandeja a esconde ao perder o foco)
  const windowHidden = () => !timer || document.visibilityState !== "visible";
  function runAction(request) {
    if (action) return;
    action = { ...request, startedAt: performance.now() };
    notice = null;
    hideStopConfirm();
    startPolling(); render();
    Api.serverAction(request).then(() => {
      if (request.kind === "start") bootUntil = performance.now() + 60000;
      const text = successText(request, seconds(action.startedAt));
      // com a janela escondida ninguém veria o toast: o resultado espera na linha do aviso
      if (windowHidden()) notice = { text, unseen: true }; else toast(text);
    }).catch(error => {
      notice = { text: typeof error === "string" ? error : (error && error.message) || "A ação do servidor falhou.", unseen: windowHidden() };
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
  const environmentLabels = { canary: "teste", final: "estável" };
  const environmentNotes = { canary: "versão de teste", final: "versão estável" };
  function renderHero() {
    const [phase, detail] = phaseText();
    const phaseNode = $("#tray-phase");
    if (phaseNode.textContent !== phase) { phaseNode.textContent = phase; phaseNode.classList.remove("is-new"); void phaseNode.offsetWidth; phaseNode.classList.add("is-new"); }
    $("#tray-detail").textContent = detail;
    const reason = snapshot && snapshot.health && snapshot.health.capacityReason;
    $("#tray-detail").title = reason && !ServidorComum.reasons[reason] ? reason : ""; // o código cru de um motivo que o app não conhece
    // o selo do cabeçalho só fica quando acrescenta algo: se o cartão grande já diz o mesmo, sai
    const [pillText, tone] = pill();
    const repeated = Boolean(action) || phase.toLowerCase().includes(pillText.toLowerCase());
    $("#tray-status").hidden = repeated;
    $("#tray-status-text").textContent = pillText;
    $("#tray-status").dataset.tone = tone;
    const environment = snapshot && snapshot.health && snapshot.health.environment;
    $("#tray-env").hidden = !environment;
    $("#tray-env").textContent = environmentLabels[environment] || environment || "";
    $("#tray-env").title = environment ? "Ambiente do servidor: " + environment + (environmentNotes[environment] ? " — " + environmentNotes[environment] : "") : "";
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
    $("#tray-notice").textContent = notice ? notice.text : "";
    $("#tray-notice").hidden = !notice;
    // sem resposta, o dono ainda pode tentar ler de novo ou iniciar o servidor; "Conectando" não mostra nada
    const down = failed || Boolean(snapshot && !snapshot.online);
    const idle = !action && performance.now() >= bootUntil;
    $("#tray-start").hidden = !(down && idle);
    $("#tray-retry").hidden = !(failed && idle);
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
    button.querySelector("span").textContent = spec.label;
    button.dataset.action = spec.kind;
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
    const list = resources(snapshot, model).filter(r => r.key !== "cpu" && r.key !== "gpu");
    if (!snapshot.hardware) bars.replaceChildren(el("p", { class: "server-bar__note", text: "Sem o monitor do servidor: a máquina não está sendo medida agora." }));
    else {
      const existing = new Map([...bars.querySelectorAll(".server-bar[data-key]")].map(node => [node.dataset.key, node]));
      bars.replaceChildren(...list.map(r => {
        const value = ServidorComum.amountText(r);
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
        node.querySelector(".server-bar__value").textContent = value;
        const meter = node.querySelector(".server-meter");
        meter.setAttribute("aria-label", r.name + ": " + value);
        meter.querySelector(".server-meter__fill").style.width = (start * 100).toFixed(1) + "%";
        const add = meter.querySelector(".server-meter__add");
        add.style.left = (start * 100).toFixed(1) + "%";
        add.style.width = r.add > 0 ? ((clamp(r.fill + r.add) - start) * 100).toFixed(1) + "%" : "0%";
        if (r.add > 0 && r.fill + r.add > 1) meter.dataset.over = "true"; else delete meter.dataset.over;
        const note = node.querySelector(".server-bar__note");
        // na janela pequena, só a VRAM leva a nota (o que o modelo somaria); as outras ficam no painel
        const text = r.key === "vram" ? r.note : "";
        note.textContent = text; note.hidden = !text;
        return node;
      }));
    }
    $("#tray-lens").textContent = model && !model.active ? "com o " + modelName(snapshot, model.id) : "";
    const hw = snapshot.hardware || {};
    const last = snapshot.live || snapshot.lastRequest;
    const sensors = [
      ["GPU", isNum(hw.gpuUtil) ? whole(hw.gpuUtil) + "%" : "–"],
      ["Temperatura", isNum(hw.gpuTempC) ? whole(hw.gpuTempC) + " °C" : "–"],
      ["Energia", isNum(hw.powerW) ? whole(hw.powerW) + " W" : "–"],
      ["Velocidade", formatSpeed(last && last.tokensPerSecond)]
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

  /* ---- Rodapé: abrir o app, o painel do servidor, encerrar com confirmação ---- */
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
  $("#tray-retry").addEventListener("click", () => { failures = 0; refresh(); });
  $("#tray-claude-official").addEventListener("click", () => runAction({ kind: "claudeOfficial" }));
  $("#tray-claude-local").addEventListener("click", () => runAction({ kind: "claudeLocal" }));

  // fora do Tauri (prévia no navegador) a página já está à vista
  if (!Api.inTauri) opened();
  render();
})();
