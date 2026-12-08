"use strict";
/*
 * Página completa do servidor (menu do usuário → Painel do servidor).
 *
 * É a UX do monitor do servidor (feat/monitor-ux: Monitor, Modelos, Rodada e Conexão) no padrão
 * do app: Visão geral, Modelos, Requisições e Conexão. Lê Api.serverDetail() a cada 2 s enquanto
 * a página está aberta. Só lê: carregar, trocar e descarregar modelos ficam no monitor, com a
 * confirmação do Windows. As regras de "cabe / não cabe" e as contas das barras são as do painel
 * lateral (serverPanel.util).
 */
(function () {
  const page = document.querySelector(".server-page");
  const { el, isNum, one, whole, tokens, tierLabel, fit, resources, amountText, phaseText } = serverPanel.util;
  const tabs = [...page.querySelectorAll("[data-srv-tab]")];
  const panels = Object.fromEntries([...page.querySelectorAll("[data-srv-panel]")].map(p => [p.dataset.srvPanel, p]));
  const foot = page.querySelector("#srv-foot");
  const GiB = 1024 ** 3;
  let detail = null;
  let timer = null;
  let current = "overview";
  let picked = null;      // modelo escolhido na aba Modelos: vira a lente da página
  let filter = "all";     // filtro das requisições
  let pointerDown = false;
  let lastConnection = "";

  /* ---- Formatos ---- */
  const time = iso => { const d = new Date(iso); return isNaN(d) ? "–" : d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit", second: "2-digit" }); };
  const dateTime = iso => { const d = new Date(iso); return isNaN(d) ? "–" : d.toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" }); };
  function duration(ms) {
    if (!isNum(ms)) return "–";
    if (ms < 1000) return whole(ms) + " ms";
    if (ms < 60000) return one(ms / 1000) + " s";
    return Math.floor(ms / 60000) + " min " + Math.round((ms % 60000) / 1000) + " s";
  }
  const gib = bytes => isNum(bytes) ? one(bytes / GiB) + " GiB" : "–";
  const mib = value => !isNum(value) ? "–" : value >= 1024 ? one(value / 1024) + " GiB" : whole(value) + " MiB";
  const rate = bps => !isNum(bps) ? "–" : bps >= 1048576 ? one(bps / 1048576) + " MB/s" : whole(bps / 1024) + " KB/s";
  const plain = name => String(name || "").replace(/\.exe$/i, "");

  /* ---- Os dados como vieram ---- */
  const snap = () => (detail && detail.snapshot) || null;
  const status = () => (snap() && snap().edge && snap().edge.status) || (detail && detail.status) || null;
  const modelEntry = id => ((status() && status().model_statuses) || []).find(m => m.id === id) || null;
  const manifestModel = id => ((status() && status().models) || []).find(m => m.id === id) || null;
  const appModel = id => typeof allModels !== "undefined" ? allModels.find(m => m.id === id) || null : null;
  const viewModel = id => detail && detail.view.models.find(m => m.id === id);
  /** O nome do manifesto como título: "Qwen 4 35B-A3B · UD-IQ1_M · 512k context". */
  function displayName(id) {
    const manifest = manifestModel(id);
    const name = (manifest && manifest.display_name) || (viewModel(id) && viewModel(id).name) || id;
    return String(name || "–").split("|").map(part => part.trim()).filter(Boolean).join(" · ");
  }
  /** As requisições medidas: as do monitor (todas as fontes) ou, sem ele, as do edge. */
  function requestList() {
    if (snap() && Array.isArray(snap().requests)) return snap().requests;
    const recent = (detail && detail.inference && detail.inference.recent) || [];
    return recent.map(r => ({ ...r, via: "edge", source_label: "IA Local" }));
  }
  function lens() {
    const view = detail && detail.view;
    if (!view || !view.online) return null;
    const known = id => id && view.models.some(m => m.id === id);
    const starting = view.models.find(m => m.starting);
    if (starting) return { id: starting.id, why: "carregando" };
    if (known(picked)) return { id: picked, why: "escolhido em Modelos" };
    const composer = typeof selectedModel === "function" && selectedModel();
    if (composer && known(composer.id)) return { id: composer.id, why: composer.id === view.activeModel ? "carregado" : "no compositor" };
    if (known(view.activeModel)) return { id: view.activeModel, why: "carregado" };
    if (known(view.publicModel)) return { id: view.publicModel, why: "público" };
    return null;
  }

  /* ---- Peças ---- */
  function section(title, hint, ...children) {
    return el("section", { class: "srv-section" },
      el("div", { class: "srv-section__head" }, el("h2", { text: title }), hint || null), ...children);
  }
  const hint = text => text ? el("span", { class: "srv-hint", text }) : null;
  function linkTo(tab, text) {
    const button = el("button", { type: "button", class: "srv-link", text });
    button.addEventListener("click", () => select(tab, true));
    return button;
  }
  const empty = text => el("p", { class: "mem-state", text });
  function meter(fill, add) {
    const clamp = part => Math.max(0, Math.min(1, part || 0));
    const node = el("div", { class: "server-meter" }, el("span", { class: "server-meter__fill", style: "width:" + (clamp(fill) * 100).toFixed(1) + "%" }));
    if (add > 0) {
      node.append(el("span", { class: "server-meter__add", style: "left:" + (clamp(fill) * 100).toFixed(1) + "%;width:" + ((clamp(fill + add) - clamp(fill)) * 100).toFixed(1) + "%" }));
      if (fill + add > 1) node.dataset.over = "true";
    }
    return node;
  }
  /** Minigráfico da última hora (ou do que o monitor guardou), sem eixo: só a forma. */
  function spark(series) {
    const values = Array.isArray(series) ? series.slice(-90) : [];
    const known = values.filter(isNum);
    if (known.length < 2) return null;
    const min = Math.min(...known), max = Math.max(...known), span = max - min || 1;
    const step = 100 / Math.max(1, values.length - 1);
    const points = values.map((v, i) => isNum(v) ? (i * step).toFixed(2) + "," + (22 - ((v - min) / span) * 20).toFixed(2) : null).filter(Boolean).join(" ");
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("class", "srv-spark"); svg.setAttribute("viewBox", "0 0 100 24");
    svg.setAttribute("preserveAspectRatio", "none"); svg.setAttribute("aria-hidden", "true");
    const line = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
    line.setAttribute("points", points);
    svg.append(line);
    return svg;
  }
  function tile(name, value, unit, sub, series) {
    return el("div", { class: "srv-card srv-tile" },
      el("p", { class: "srv-tile__name", text: name }),
      // sem leitura, só o traço: "– tok/s" parece um número
      el("p", { class: "srv-big" }, value, unit && value !== "–" ? el("span", { class: "srv-unit", text: " " + unit }) : null),
      sub ? el("p", { class: "srv-note", text: sub }) : null, spark(series));
  }
  function tag(verdict) { return el("span", { class: "server-tag", "data-tone": verdict.tone, text: verdict.tag }); }

  /* ---- Linha do tempo (as frases do monitor) ---- */
  const verbs = { switch: "Troca para", unload: "Descarregar", stop_source: "Encerrar" };
  const advisoryLabels = { gpu_video_engine: "gravação de vídeo na GPU", desktop_vram_over_reserve: "VRAM dos outros programas acima da reserva",
    vram_paging: "VRAM paginando", gpu_hot: "GPU quente", edge_status_stale: "status do edge atrasado" };
  const reasonWords = { insufficient_commit_headroom: "sem folga de commit", insufficient_physical_memory: "sem RAM física suficiente",
    insufficient_vram_budget: "excede o orçamento de VRAM declarado", artifact_missing: "o arquivo dos pesos não está no disco" };
  function eventText(e) {
    const name = e.model ? displayName(e.model) : "o modelo";
    const by = e.detail === "operation" ? "pedido pelo monitor" : e.detail === "request" ? "pela primeira requisição" : "";
    const target = e.detail === "stop_source" ? e.source || "" : name;
    switch (e.code) {
      case "monitor_started": return ["Monitor iniciado", ""];
      case "edge_up": return ["Servidor respondendo", ""];
      case "edge_down": return ["Servidor sem resposta", "o monitor continua tentando a cada segundo"];
      case "model_loading": return ["Carregando " + name, by];
      case "model_loaded": return [name + " pronto", [isNum(e.value) ? "carregou em " + duration(e.value) : "", by].filter(Boolean).join(" · ")];
      case "model_unloaded": return [name + " descarregado", ""];
      case "op_requested": return [(verbs[e.detail] || "Operação") + " " + target, "aguardando a confirmação no Windows"];
      case "op_confirmed": return ["Confirmado no Windows", (verbs[e.detail] || "operação") + " " + target];
      case "op_succeeded": return [e.detail === "unload" ? name + " descarregado pelo monitor" : e.detail === "stop_source" ? (e.source || "Processo") + " encerrado" : "Troca para " + name + " concluída", isNum(e.value) ? "em " + duration(e.value) : ""];
      case "op_failed": return ["Operação falhou", (e.detail || "").split(":")[1] || ""];
      case "op_declined": return ["Operação cancelada na confirmação", (verbs[e.detail] || "") + " " + target];
      case "op_expired": return ["A confirmação expirou", "nada foi feito"];
      case "request_failed": return ["Requisição recusada" + (isNum(e.value) ? " (" + e.value + ")" : ""), name + (e.detail ? " · " + e.detail : "")];
      case "vram_pressure": return [e.detail === "pressured" ? "VRAM cheia: paginando pela PCIe" : e.detail === "elevated" ? "VRAM quase cheia" : "VRAM normal de novo", e.model ? name : ""];
      case "capacity_changed": return [name + (e.value === 1 ? " voltou a caber" : " deixou de caber"), e.value === 1 ? "" : reasonWords[e.detail] || e.detail || ""];
      case "external_started": return [(e.source || "Outra ferramenta") + " carregou um modelo", e.model || ""];
      case "external_stopped": return [(e.source || "Outra ferramenta") + " liberou o modelo", ""];
      case "advisory_raised": return ["Aviso: " + (advisoryLabels[e.detail] || e.detail), plain(e.source)];
      case "advisory_cleared": return ["Resolvido: " + (advisoryLabels[e.detail] || e.detail), plain(e.source)];
      default: return [e.code || "Evento", e.detail || ""];
    }
  }
  function events(list) {
    if (!list.length) return empty("Nada aconteceu desde que o monitor começou a contar.");
    return el("ul", { class: "srv-events" }, ...list.map(e => {
      const [text, sub] = eventText(e);
      return el("li", { "data-severity": e.severity || "info" }, el("time", { datetime: e.at || "", text: time(e.at) }),
        el("span", null, el("strong", { text }), sub ? el("span", { class: "srv-note", text: sub }) : null));
    }));
  }

  /* ---- Tabela de requisições ---- */
  function requestsTable(list) {
    if (!list.length) return empty("Nenhuma requisição medida ainda.");
    const head = ["Hora", "Modelo", "Origem", "Status", "Prompt", "Cache", "Saída", "Tok/s", "Duração"];
    const numeric = new Set(["Prompt", "Cache", "Saída", "Tok/s", "Duração"]);
    const row = r => el("tr", { "data-failed": String(isNum(r.status) && r.status >= 400) },
      el("td", { text: time(r.started_at) }),
      el("td", { class: "srv-col-model", title: r.model || "", text: r.model ? displayName(r.model) : "–" }),
      el("td", { text: r.source_label || (r.via === "edge" ? "IA Local" : "–") }),
      el("td", { text: isNum(r.status) ? String(r.status) : r.finish || "–" }),
      el("td", { class: "n", text: tokens(r.prompt_tokens) }),
      el("td", { class: "n", text: tokens(r.cached_tokens) }),
      el("td", { class: "n", text: tokens(r.output_tokens) + (r.output_estimated ? "*" : "") }),
      el("td", { class: "n", text: isNum(r.decode_tokens_per_second) ? one(r.decode_tokens_per_second) : "–" }),
      el("td", { class: "n", text: duration(r.duration_ms) }));
    return el("div", { class: "srv-table-wrap" }, el("table", { class: "srv-table" },
      el("thead", null, el("tr", null, ...head.map(h => el("th", { scope: "col", class: numeric.has(h) ? "n" : null, text: h })))),
      el("tbody", null, ...list.map(row))));
  }

  /* ---- Visão geral ---- */
  function renderOverview() {
    const view = detail.view;
    const [title, sub] = phaseText(view);
    const phases = [["idle", "Ocioso"], ["queued", "Na fila"], ["loading", "Carregando"], ["prompt", "Lendo o prompt"], ["generating", "Gerando"]];
    const hero = el("section", { class: "srv-card srv-hero", "aria-live": "polite" },
      el("div", { class: "srv-phases", "aria-hidden": "true" }, ...phases.map(([key, label]) => el("span", { "data-on": String(view.online && view.phase === key), text: label }))),
      el("p", { class: "srv-phase", text: title }), el("p", { class: "srv-note srv-phase-sub", text: sub }));
    if (view.phase === "loading" && isNum(view.loadProgress)) hero.append(meter(view.loadProgress, 0));
    const blocks = [hero];
    if (!view.online) { panels.overview.replaceChildren(...blocks); return; }

    const focus = lens();
    const model = focus && view.models.find(m => m.id === focus.id);
    const verdict = model && fit(model);
    const cards = resources(view, model).filter(r => r.key !== "cpu").map(r => el("div", { class: "srv-card srv-res" },
      el("p", { class: "srv-tile__name", text: r.name }),
      el("p", { class: "srv-big" }, r.amount, el("span", { class: "srv-unit", text: r.of ? " / " + r.of + " " + r.unit : " " + r.unit })),
      meter(r.fill, r.add), r.note ? el("p", { class: "srv-note", text: r.note }) : null));
    blocks.push(section("Recursos", hint(model ? "para o " + displayName(model.id) + " (" + focus.why + ")" : ""),
      verdict ? el("p", { class: "server-fit" }, tag(verdict), el("span", { text: [verdict.text !== verdict.tag && verdict.text !== "Carregado" ? verdict.text : "", verdict.detail].filter(Boolean).join(" · ") })) : null,
      cards.length ? el("div", { class: "srv-grid" }, ...cards) : empty("Sem o monitor do servidor: a máquina não está sendo medida agora.")));

    const hw = view.hardware || {};
    const history = (snap() && snap().history) || {};
    const live = view.live, last = view.lastRequest;
    const speed = live && isNum(live.tokensPerSecond) ? live.tokensPerSecond : last && last.tokensPerSecond;
    const lastRecord = requestList()[0];
    const ctxModel = lastRecord && lastRecord.model;
    const entry = ctxModel && modelEntry(ctxModel);
    const tierTokens = (() => {
      const loaded = ctxModel && viewModel(ctxModel) && viewModel(ctxModel).loadedTier;
      const profile = ctxModel && appModel(ctxModel) && appModel(ctxModel).profile;
      const tier = loaded && profile && profile.tiers.find(t => t.name === loaded);
      return tier ? tier.tokens : entry && entry.context_tokens;
    })();
    const used = lastRecord && isNum(lastRecord.prompt_tokens) ? lastRecord.prompt_tokens + (lastRecord.output_tokens || 0) : null;
    const cacheShare = lastRecord && isNum(lastRecord.cached_tokens) && lastRecord.prompt_tokens > 0 ? Math.round(lastRecord.cached_tokens / lastRecord.prompt_tokens * 100) : null;
    const compact = entry && entry.profile && entry.profile.compact_threshold_tokens;
    blocks.push(section("Sensores", hint(view.monitor ? "a última hora no traço" : ""), el("div", { class: "srv-grid srv-tiles" },
      tile("Velocidade", isNum(speed) ? whole(speed) : "–", "tok/s", live ? "gerando agora" : last ? "última resposta" : "nenhuma requisição ainda", history.tokens_per_second),
      tile("Contexto", used !== null && tierTokens ? (used > 0 && used / tierTokens < 0.005 ? "<1" : whole(used / tierTokens * 100)) : "–", "%",
        used !== null ? [tokens(used) + (tierTokens ? " de " + tokens(tierTokens) : ""), cacheShare !== null ? "cache " + cacheShare + "%" : "", isNum(compact) ? "compacta em " + tokens(compact) : ""].filter(Boolean).join(" · ") : "da última requisição medida", null),
      tile("Energia", isNum(hw.powerW) ? whole(hw.powerW) : "–", "W", hw.gpuName || "placa de vídeo", history.power_w),
      tile("Temperatura", isNum(hw.gpuTempC) ? whole(hw.gpuTempC) : "–", "°C", "núcleo da GPU", history.gpu_temp_c),
      tile("CPU", isNum(hw.cpuUtil) ? whole(hw.cpuUtil) : "–", "%", hw.cpuName || "", history.cpu_util),
      tile("Disco", rate(hw.diskBytesPerSecond), "", "leitura e escrita", history.disk_bytes_per_second),
      tile("Memória compartilhada", isNum(hw.vramSharedMiB) ? one(hw.vramSharedMiB / 1024) : "–", "GiB", "memória do sistema usada pela GPU", history.vram_shared_mib))));

    if (view.advisories.length) blocks.push(section("Avisos", null, el("ul", { class: "server-advice" },
      ...view.advisories.map(a => el("li", null, el("strong", { text: a.title }), a.detail ? el("span", { text: a.detail }) : null)))));

    const sources = (snap() && snap().sources) || [];
    if (sources.length) blocks.push(section("Outras ferramentas com modelo", hint("fora do IA Local"), el("ul", { class: "srv-rows" }, ...sources.map(source => {
      const models = [...(source.models || []).map(m => m.id + " (carregado)"), ...(source.library || []).map(m => m.id)];
      return el("li", { class: "mem-item" }, el("div", { class: "mem-item__main" },
        el("span", { class: "mem-item__title", text: source.label || source.kind || "Ferramenta" }),
        el("span", { class: "mem-item__meta", text: [plain(source.process), source.endpoint, source.activity === "busy" ? "em uso" : source.activity === "idle" ? "parada" : source.activity].filter(Boolean).join(" · ") }),
        models.length ? el("span", { class: "mem-item__text", text: models.join(" · ") }) : null),
        isNum(source.vram_dedicated_mib) ? el("span", { class: "server-tag", text: mib(source.vram_dedicated_mib) + " de VRAM" }) : null);
    }))));

    blocks.push(section("Requisições recentes", linkTo("requests", "Ver todas"), requestsTable(requestList().slice(0, 6))));
    blocks.push(section("Linha do tempo", linkTo("requests", "Ver todos os eventos"), events(((snap() && snap().timeline) || []).slice(0, 8))));
    panels.overview.replaceChildren(...blocks);
  }

  /* ---- Modelos ---- */
  const capabilityNames = [["chat_completions", "Chat"], ["streaming", "Streaming"], ["function_calling", "Ferramentas"], ["structured_output", "JSON estruturado"], ["reasoning", "Raciocínio"], ["responses", "Responses"]];
  const roleNames = { chat: "só chat", agent: "só agente", both: "chat e agente" };
  function modelDetail(id) {
    const model = viewModel(id);
    if (!model) return empty("Escolha um modelo na lista.");
    const entry = modelEntry(id) || {};
    const profile = entry.profile || {};
    const verdict = fit(model);
    const caps = (manifestModel(id) && manifestModel(id).capabilities) || null;
    const app = appModel(id);
    const c = model.capacity || {};
    const rows = [
      ["Contexto", isNum(entry.context_tokens) ? tokens(entry.context_tokens) : "–"],
      ["Degraus", app && app.profile && app.profile.tiers.length ? app.profile.tiers.map(t => t.label || tierLabel(t.name)).join(" · ") : "–"],
      ["Saída máx.", isNum(profile.n_predict) ? tokens(profile.n_predict) : isNum(profile.max_output_tokens) ? tokens(profile.max_output_tokens) : "–"],
      ["Cache K/V", profile.cache_type_k ? profile.cache_type_k + " / " + (profile.cache_type_v || profile.cache_type_k) : "–"],
      ["Pesos", profile.weights || "–"],
      ["Limite de raciocínio", isNum(profile.reasoning_budget) ? tokens(profile.reasoning_budget) + " tokens" : "–"],
      ["Compactação", isNum(profile.compact_threshold_tokens) ? "em " + tokens(profile.compact_threshold_tokens) : "–"],
      ["MoE na CPU", profile.moe_offload && isNum(profile.moe_offload.cpu_moe_layers) ? profile.moe_offload.cpu_moe_layers + " camadas" : null],
      ["Runtime", entry.runtime ? [entry.runtime.engine, entry.runtime.variant, entry.runtime.backend].filter(Boolean).join(" · ") : "–"],
      ["Checkpoints", entry.checkpoints && isNum(entry.checkpoints.ctx_checkpoints) ? entry.checkpoints.ctx_checkpoints + " por sessão" + (entry.checkpoints.runtime_capable ? "" : " (runtime sem suporte)") : "–"],
      ["Requer", [isNum(c.requiredCommitGiB) ? "commit " + one(c.requiredCommitGiB) + " GiB" : "", isNum(c.requiredPhysicalGiB) ? "RAM " + one(c.requiredPhysicalGiB) + " GiB" : "", isNum(c.requiredVramGiB) ? "VRAM " + one(c.requiredVramGiB) + " GiB" : ""].filter(Boolean).join(" · ") || "–"],
      ["No app", app ? roleNames[app.role] || app.role : "não listado"]
    ].filter(([, value]) => value !== null);
    const tags = [tag(verdict)];
    if (detail.view.publicModel === id) tags.unshift(el("span", { class: "server-tag", text: "Público" }));
    if (entry.capacity && entry.capacity.measured === false) tags.push(el("span", { class: "server-tag", text: "Recursos estimados" }));
    return el("section", { class: "srv-card srv-detail", "aria-label": "Modelo escolhido" },
      el("h2", { class: "srv-detail__name", text: displayName(id) }), el("p", { class: "srv-mono", text: id }),
      el("div", { class: "srv-tags" }, ...tags),
      verdict.text && verdict.text !== verdict.tag && verdict.text !== "Carregado" ? el("p", { class: "srv-note", text: [verdict.text, verdict.detail].filter(Boolean).join(" · ") }) : null,
      el("dl", { class: "srv-dl" }, ...rows.map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value })))),
      el("div", { class: "srv-section__head" }, el("h3", { text: "Habilidades" }), hint(caps ? "declaradas no manifesto" : "")),
      caps ? el("ul", { class: "srv-caps", "aria-label": "Habilidades do modelo" }, ...capabilityNames.map(([key, label]) =>
        el("li", { "data-on": String(Boolean(caps[key])), title: caps[key] ? "Liberada" : "Não liberada", text: label })))
        : el("p", { class: "srv-note", text: "O servidor não informou as habilidades deste modelo." }));
  }
  function renderModels() {
    const view = detail.view;
    if (!view.online) { panels.models.replaceChildren(empty("O servidor está desligado: os modelos aparecem quando ele voltar.")); return; }
    const focus = picked && viewModel(picked) ? picked : (lens() || {}).id;
    const list = el("ul", { class: "srv-model-list", "aria-label": "Modelos do IA Local" }, ...view.models.map(model => {
      const verdict = fit(model);
      const button = el("button", { type: "button", class: "server-model srv-model", "aria-pressed": String(model.id === focus), "data-key": "model-" + model.id },
        el("span", { class: "server-model__top" }, el("span", { class: "server-model__name", text: displayName(model.id) }), tag(verdict)),
        verdict.text && verdict.text !== verdict.tag && verdict.text !== "Carregado" ? el("span", { class: "server-model__note", text: verdict.text }) : null);
      button.addEventListener("click", () => { picked = model.id; render(); });
      return el("li", null, button);
    }));
    const hw = (snap() && snap().hardware) || {};
    const gpu = (hw.gpu_processes || []).slice().sort((a, b) => (b.vram_dedicated_mib || 0) - (a.vram_dedicated_mib || 0));
    const ram = (hw.memory_consumers || []).slice(0, 8);
    const machine = section("Esta máquina", hint(view.monitor ? "" : "sem o monitor, sem leitura dos processos"),
      el("div", { class: "srv-split srv-split--even" },
        el("div", null, el("h3", { class: "srv-sub", text: "Processos na GPU" }), gpu.length ? el("ul", { class: "srv-plain" }, ...gpu.map(p =>
          el("li", null, el("span", { text: plain(p.name) + (p.tool ? " · " + p.tool : "") }), el("span", { class: "srv-num", text: mib(p.vram_dedicated_mib) + (isNum(p.gpu_util) ? " · " + whole(p.gpu_util) + "%" : "") }))))
          : el("p", { class: "srv-note", text: "Nenhum processo relevante está usando a GPU." })),
        el("div", null, el("h3", { class: "srv-sub", text: "Quem ocupa a RAM" }), ram.length ? el("ul", { class: "srv-plain" }, ...ram.map(p =>
          el("li", null, el("span", { text: plain(p.name) + (p.count > 1 ? " ×" + p.count : "") }), el("span", { class: "srv-num", text: gib(p.working_set_bytes) }))))
          : el("p", { class: "srv-note", text: "Sem leitura dos processos." }))));
    const others = ((snap() && snap().sources) || []).flatMap(source => [...(source.models || []).map(m => [source, m, true]), ...(source.library || []).map(m => [source, m, false])]);
    const blocks = [
      el("div", { class: "srv-split" }, section("Modelos", hint(view.models.length + (view.models.length === 1 ? " modelo" : " modelos")), list), modelDetail(focus)),
      machine
    ];
    if (others.length) blocks.push(section("Modelos de outras ferramentas", null, el("ul", { class: "srv-plain" }, ...others.map(([source, m, loaded]) =>
      el("li", null, el("span", { text: m.id + " · " + (source.label || source.kind) }),
        el("span", { class: "srv-num", text: [m.params, m.quantization, isNum(m.context_max) ? tokens(m.context_max) : "", loaded ? "carregado" : ""].filter(Boolean).join(" · ") }))))));
    panels.models.replaceChildren(...blocks);
  }

  /* ---- Requisições ---- */
  function renderRequests() {
    const all = requestList();
    const isFailed = r => (isNum(r.status) && r.status >= 400) || r.finish === "error";
    const shown = all.filter(r => filter === "all" || (filter === "failed" ? isFailed(r) : filter === "edge" ? r.via === "edge" : r.via !== "edge"));
    const sum = key => shown.reduce((total, r) => total + (isNum(r[key]) ? r[key] : 0), 0);
    const mean = key => { const values = shown.map(r => r[key]).filter(isNum); return values.length ? values.reduce((a, b) => a + b, 0) / values.length : null; };
    const totals = [["Requisições", whole(shown.length)], ["Falhas", whole(shown.filter(isFailed).length)], ["Prompt", tokens(sum("prompt_tokens"))],
      ["Cache", tokens(sum("cached_tokens"))], ["Saída", tokens(sum("output_tokens"))],
      ["Leitura média", isNum(mean("prompt_tokens_per_second")) ? whole(mean("prompt_tokens_per_second")) + " tok/s" : "–"],
      ["Geração média", isNum(mean("decode_tokens_per_second")) ? one(mean("decode_tokens_per_second")) + " tok/s" : "–"]];
    const filters = [["all", "Todas"], ["edge", "IA Local"], ["external", "Externas"], ["failed", "Falhas"]];
    const chips = el("div", { class: "mem-tabs srv-filters", role: "group", "aria-label": "Filtrar requisições" }, ...filters.map(([key, label]) => {
      const chip = el("button", { type: "button", class: "pg-chip mem-tab", "aria-pressed": String(filter === key), "data-key": "filter-" + key, text: label });
      chip.addEventListener("click", () => { filter = key; render(); });
      return chip;
    }));
    panels.requests.replaceChildren(
      section("No período", hint(snap() ? "o que o monitor guarda: até 512 requisições e a última hora" : "as últimas do edge"),
        el("dl", { class: "srv-totals" }, ...totals.map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value }))))),
      section("Requisições", chips, requestsTable(shown)),
      section("Eventos", null, events((snap() && snap().timeline) || [])));
  }

  /* ---- Conexão ---- */
  function copyButton(text, label) {
    const svgNs = "http://www.w3.org/2000/svg";
    const icon = document.createElementNS(svgNs, "svg");
    icon.setAttribute("class", "pg-icon"); icon.setAttribute("aria-hidden", "true");
    const use = document.createElementNS(svgNs, "use"); use.setAttribute("href", "#i-copy");
    icon.append(use);
    const button = el("button", { type: "button", class: "pg-icon-btn srv-copy", "aria-label": "Copiar " + label, title: "Copiar" }, icon);
    button.addEventListener("click", () => {
      const done = () => toast(label + " copiado.");
      if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done, () => toast("Não foi possível copiar: selecione o endereço."));
      else toast("Não foi possível copiar: selecione o endereço.");
    });
    return button;
  }
  function renderConnection() {
    const ends = detail.endpoints || {};
    const st = status() || {};
    const deployment = st.deployment || null;
    const runtimes = st.runtimes || [];
    const signature = JSON.stringify([ends, deployment, runtimes, detail.view.publicModel]);
    if (signature === lastConnection && panels.connection.childElementCount) return; // sem mudança: a seleção de texto fica
    lastConnection = signature;
    const endpoint = (label, url, note) => el("li", { class: "mem-item srv-endpoint" },
      el("div", { class: "mem-item__main" }, el("span", { class: "mem-item__title", text: label }), el("code", { class: "srv-mono", text: url || "–" }), note ? el("span", { class: "mem-item__meta", text: note }) : null),
      url ? copyButton(url, "Endereço " + label) : null);
    const blocks = [
      section("Endpoints", hint("para conectar outros clientes a este servidor"), el("ul", { class: "srv-rows" },
        endpoint("OpenAI", ends.openai, "Chat Completions e Responses; pedem a credencial de inferência"),
        endpoint("Anthropic", ends.anthropic, "Messages, como em ANTHROPIC_BASE_URL; pede a credencial do gateway"),
        endpoint("Controle", ends.control, "status e telemetria, sem credencial"),
        endpoint("Monitor", ends.monitor, "a página do monitor, com carregar e descarregar")),
        el("p", { class: "srv-note", text: "O modelo público é " + (detail.view.publicModel ? displayName(detail.view.publicModel) : "–") + ". As credenciais ficam no Gerenciador de Credenciais do Windows; o app as lê lá e nunca as mostra." }))
    ];
    blocks.push(section("Implantação", null, deployment ? el("dl", { class: "srv-dl" }, ...[
      ["Ambiente", deployment.environment], ["Release", deployment.release], ["Versão", deployment.version || st.version],
      ["Commit", deployment.commit ? deployment.commit + (deployment.source_dirty ? " (com alterações locais)" : "") : null],
      ["Estado", deployment.status], ["Criada em", deployment.created_utc ? dateTime(deployment.created_utc) : null]
    ].filter(([, v]) => v).map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value }))))
      : el("p", { class: "srv-note", text: st.version ? "Versão " + st.version + "; o servidor não informou a implantação." : "O servidor não informou a implantação." })));
    blocks.push(section("Runtimes", null, runtimes.length ? el("ul", { class: "srv-plain" }, ...runtimes.map(r =>
      el("li", null, el("span", { text: r.id }), el("span", { class: "srv-num", text: [r.engine, r.variant, r.backend, r.commit, r.checkpoint_capable ? "com checkpoints" : ""].filter(Boolean).join(" · ") }))))
      : el("p", { class: "srv-note", text: "O servidor não informou os runtimes." })));
    blocks.push(section("Segurança", null, el("ul", { class: "srv-bullets" },
      el("li", { text: "Esta página só lê: números, nomes de modelos e de programas. Prompts e respostas não saem do servidor." }),
      el("li", { text: "Carregar, trocar e descarregar modelos ficam na bandeja do app." }),
      el("li", { text: "O status, a telemetria e o monitor escutam só em 127.0.0.1." }))));
    panels.connection.replaceChildren(...blocks);
  }

  /* ---- Abas, leitura e rodapé ---- */
  function select(name, focus) {
    current = name;
    tabs.forEach(tab => {
      const on = tab.dataset.srvTab === name;
      tab.setAttribute("aria-selected", String(on));
      tab.tabIndex = on ? 0 : -1;
      if (on && focus) tab.focus();
    });
    Object.entries(panels).forEach(([key, panel]) => { panel.hidden = key !== name; });
    render();
  }
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => select(tab.dataset.srvTab, false));
    tab.addEventListener("keydown", event => {
      const move = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!move) return;
      event.preventDefault();
      select(tabs[(index + move + tabs.length) % tabs.length].dataset.srvTab, true);
    });
  });
  page.addEventListener("pointerdown", () => { pointerDown = true; });
  window.addEventListener("pointerup", () => { pointerDown = false; });

  function render() {
    if (!detail) { foot.textContent = "Lendo o servidor…"; return; }
    if (pointerDown) return; // não troca o botão debaixo do clique
    const focusedKey = document.activeElement && page.contains(document.activeElement) && document.activeElement.dataset.key;
    const counts = { models: detail.view.models.length, requests: requestList().length };
    page.querySelectorAll("[data-srv-count]").forEach(node => { node.textContent = counts[node.dataset.srvCount] ? String(counts[node.dataset.srvCount]) : ""; });
    ({ overview: renderOverview, models: renderModels, requests: renderRequests, connection: renderConnection })[current]();
    if (focusedKey) { const again = page.querySelector('[data-key="' + focusedKey + '"]'); if (again) again.focus(); }
    foot.textContent = !detail.view.online ? "O servidor não respondeu. A página tenta de novo a cada 2 s."
      : detail.view.monitor ? "Dados do monitor do servidor e do edge, atualizados a cada 2 s." : "Só os dados do edge: o monitor do servidor não respondeu, e a máquina não está sendo medida.";
  }
  function refresh() {
    Api.serverDetail().then(next => { detail = next; render(); }).catch(() => { foot.textContent = "Não foi possível ler o servidor agora."; });
  }
  function onRoute() {
    const open = typeof activeRoute !== "undefined" && activeRoute === "servidor";
    clearInterval(timer); timer = null;
    if (!open) { picked = null; return; }
    // A página completa substitui a gaveta, inclusive quando aberta pelo menu do usuário.
    serverPanel.setOpen(false, { remember: false });
    const title = page.querySelector("h1");
    title.tabIndex = -1;
    title.focus({ preventScroll: true });
    lastConnection = "";
    refresh();
    timer = setInterval(() => { if (document.visibilityState === "visible") refresh(); }, 2000);
  }
  document.addEventListener("ia:route", onRoute);
  document.querySelectorAll("[data-open-server-page]").forEach(button => button.addEventListener("click", () => navigate("servidor")));
  onRoute();
})();
