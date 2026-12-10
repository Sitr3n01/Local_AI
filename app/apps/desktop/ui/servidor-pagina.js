"use strict";
/*
 * Página completa do servidor (menu do usuário → Painel do servidor).
 *
 * É a UX do monitor do servidor (feat/monitor-ux: Monitor, Modelos, Rodada e Conexão) no padrão
 * do app: Visão geral, Modelos, Requisições e Conexão. Lê Api.serverDetail() a cada 2 s enquanto
 * a página está aberta. Aqui só se lê: a única ação no servidor da janela principal é ejetar o
 * modelo (painel lateral); carregar, trocar e iniciar ficam na bandeja. Formatos, nomes, o
 * "cabe / não cabe" e as barras vêm de servidor-comum.js, as mesmas do painel lateral e da bandeja.
 */
(function () {
  const page = document.querySelector(".server-page");
  const { el, isNum, one, whole, formatCount, formatWindow, tierLabel, formatMiB, formatBytes, formatRate, formatSpeed, fit, fitLine, resources } = ServidorComum;
  const tabs = [...page.querySelectorAll("[data-srv-tab]")];
  const panels = Object.fromEntries([...page.querySelectorAll("[data-srv-panel]")].map(p => [p.dataset.srvPanel, p]));
  const foot = page.querySelector("#srv-foot");
  let detail = null;
  let failingSince = null; // desde quando a leitura falha (performance.now()), com dados velhos na tela
  let failed = false;      // a leitura falhou e ainda não há dado nenhum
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
  const plain = name => String(name || "").replace(/\.exe$/i, "");

  /* ---- Os dados como vieram ---- */
  const snap = () => (detail && detail.snapshot) || null;
  const status = () => (snap() && snap().edge && snap().edge.status) || (detail && detail.status) || null;
  const modelEntry = id => ((status() && status().model_statuses) || []).find(m => m.id === id) || null;
  const manifestModel = id => ((status() && status().models) || []).find(m => m.id === id) || null;
  const appModel = id => typeof allModels !== "undefined" ? allModels.find(m => m.id === id) || null : null;
  const viewModel = id => detail && detail.view.models.find(m => m.id === id);
  /** O nome do modelo: o mesmo da bandeja e do painel lateral (a quantização vai para o detalhe). */
  const displayName = id => ServidorComum.modelName(detail && detail.view, id);
  /** As requisições medidas: as do monitor (todas as fontes) ou, sem ele, as do servidor. */
  function requestList() {
    if (snap() && Array.isArray(snap().requests)) return snap().requests;
    const recent = (detail && detail.inference && detail.inference.recent) || [];
    return recent.map(r => ({ ...r, via: "edge", source_label: "Local AI" }));
  }
  function lens() {
    const chosen = ServidorComum.composer();
    return ServidorComum.lens(detail && detail.view, { picked, composerId: chosen ? chosen.id : null });
  }
  const lensHint = (model, focus) => model ? hint("para o " + displayName(model.id), ServidorComum.lensWhy[focus.why]) : null;

  /* ---- Peças ---- */
  function section(title, hint, ...children) {
    return el("section", { class: "srv-section" },
      el("div", { class: "srv-section__head" }, el("h2", { text: title }), hint || null), ...children);
  }
  const hint = (text, title) => text ? el("span", { class: "srv-hint", title, text }) : null;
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
    vram_paging: "VRAM paginando", gpu_hot: "GPU quente", edge_status_stale: "status do servidor atrasado" };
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
      case "capacity_changed": return [name + (e.value === 1 ? " voltou a caber" : " deixou de caber"), e.value === 1 ? "" : ServidorComum.reasons[e.detail] || (e.detail ? "motivo desconhecido" : "")];
      case "external_started": return [(e.source || "Outra ferramenta") + " carregou um modelo", e.model || ""];
      case "external_stopped": return [(e.source || "Outra ferramenta") + " liberou o modelo", ""];
      case "advisory_raised": return ["Aviso: " + (advisoryLabels[e.detail] || "aviso do servidor"), plain(e.source)];
      case "advisory_cleared": return ["Resolvido: " + (advisoryLabels[e.detail] || "aviso do servidor"), plain(e.source)];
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
    const head = ["Hora", "Modelo", "Origem", "Status", "Entrada", "Cache", "Saída", "Tokens/s", "Duração"];
    const numeric = new Set(["Entrada", "Cache", "Saída", "Tokens/s", "Duração"]);
    const row = r => el("tr", { "data-failed": String(isNum(r.status) && r.status >= 400) },
      el("td", { text: time(r.started_at) }),
      el("td", { class: "srv-col-model", title: r.model || "", text: r.model ? displayName(r.model) : "–" }),
      el("td", { text: r.source_label || (r.via === "edge" ? "Local AI" : "–") }),
      el("td", { text: isNum(r.status) ? String(r.status) : r.finish || "–" }),
      el("td", { class: "n", text: formatCount(r.prompt_tokens) }),
      el("td", { class: "n", text: formatCount(r.cached_tokens) }),
      el("td", { class: "n", text: formatCount(r.output_tokens) + (r.output_estimated ? "*" : "") }),
      el("td", { class: "n", text: isNum(r.decode_tokens_per_second) ? one(r.decode_tokens_per_second) : "–" }),
      el("td", { class: "n", text: duration(r.duration_ms) }));
    return el("div", { class: "srv-table-wrap" }, el("table", { class: "srv-table" },
      el("thead", null, el("tr", null, ...head.map(h => el("th", { scope: "col", class: numeric.has(h) ? "n" : null, text: h })))),
      el("tbody", null, ...list.map(row))));
  }

  /* ---- Visão geral ---- */
  function renderOverview() {
    const view = detail.view;
    const chosen = ServidorComum.composer();
    const [title, sub] = ServidorComum.phaseText(view, { selectedName: chosen ? chosen.name : null });
    const phases = [["idle", view.activeModel ? "Pronto" : "Ocioso"], ["queued", "Na fila"], ["loading", "Carregando"], ["prompt", "Lendo o contexto"], ["generating", "Gerando"]];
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
    blocks.push(section("Recursos", lensHint(model, focus),
      verdict ? el("p", { class: "server-fit" }, tag(verdict), el("span", { text: fitLine(verdict) })) : null,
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
      tile("Velocidade", isNum(speed) ? whole(speed) : "–", "tokens/s", live ? "gerando agora" : last ? "última resposta" : "nenhuma requisição ainda", history.tokens_per_second),
      tile("Contexto", used !== null && tierTokens ? (used > 0 && used / tierTokens < 0.005 ? "<1" : whole(used / tierTokens * 100)) : "–", "%",
        used !== null ? [formatCount(used) + (tierTokens ? " de " + formatWindow(tierTokens) : ""), cacheShare !== null ? "cache " + cacheShare + "%" : "", isNum(compact) ? "compacta em " + formatWindow(compact) : ""].filter(Boolean).join(" · ") : "da última requisição medida", null),
      tile("Energia", isNum(hw.powerW) ? whole(hw.powerW) : "–", "W", hw.gpuName || "placa de vídeo", history.power_w),
      tile("Temperatura", isNum(hw.gpuTempC) ? whole(hw.gpuTempC) : "–", "°C", "núcleo da GPU", history.gpu_temp_c),
      tile("CPU", isNum(hw.cpuUtil) ? whole(hw.cpuUtil) : "–", "%", hw.cpuName || "", history.cpu_util),
      tile("Disco", formatRate(hw.diskBytesPerSecond), "", "leitura e escrita", history.disk_bytes_per_second),
      tile("Memória compartilhada", isNum(hw.vramSharedMiB) ? one(hw.vramSharedMiB / 1024) : "–", "GiB", "memória do sistema usada pela GPU", history.vram_shared_mib))));

    if (view.advisories.length) blocks.push(section("Avisos", null, el("ul", { class: "server-advice" },
      ...view.advisories.map(a => el("li", null, el("strong", { text: a.title }), a.detail ? el("span", { text: a.detail }) : null)))));

    const sources = (snap() && snap().sources) || [];
    if (sources.length) blocks.push(section("Outras ferramentas com modelo", hint("fora do Local AI"), el("ul", { class: "srv-rows" }, ...sources.map(source => {
      const models = [...(source.models || []).map(m => m.id + " (carregado)"), ...(source.library || []).map(m => m.id)];
      return el("li", { class: "mem-item" }, el("div", { class: "mem-item__main" },
        el("span", { class: "mem-item__title", text: source.label || source.kind || "Ferramenta" }),
        el("span", { class: "mem-item__meta", text: [plain(source.process), source.endpoint, source.activity === "busy" ? "em uso" : source.activity === "idle" ? "parada" : source.activity].filter(Boolean).join(" · ") }),
        models.length ? el("span", { class: "mem-item__text", text: models.join(" · ") }) : null),
        isNum(source.vram_dedicated_mib) ? el("span", { class: "server-tag", text: formatMiB(source.vram_dedicated_mib) + " de VRAM" }) : null);
    }))));

    blocks.push(section("Requisições recentes", linkTo("requests", "Ver todas"), requestsTable(requestList().slice(0, 6))));
    blocks.push(section("Histórico do servidor e do monitor", linkTo("requests", "Ver o histórico todo"), events(((snap() && snap().timeline) || []).slice(0, 8))));
    panels.overview.replaceChildren(...blocks);
  }

  /* ---- Modelos ---- */
  const capabilityNames = [["chat_completions", "Chat", "Chat Completions"], ["streaming", "Resposta em fluxo", "Streaming: a resposta chega aos poucos"], ["function_calling", "Ferramentas", "Function calling"],
    ["structured_output", "JSON estruturado", "Structured output"], ["reasoning", "Raciocínio", "Reasoning"], ["responses", "Respostas (API)", "API Responses, da OpenAI"]];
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
      ["Contexto", isNum(entry.context_tokens) ? formatWindow(entry.context_tokens) : "–"],
      ["Tamanhos de contexto", app && app.profile && app.profile.tiers.length ? app.profile.tiers.map(t => t.label || tierLabel(t.name)).join(" · ") : "–"],
      ["Saída máxima", isNum(profile.n_predict) ? formatWindow(profile.n_predict) : isNum(profile.max_output_tokens) ? formatWindow(profile.max_output_tokens) : "–"],
      ["Cache do contexto", profile.cache_type_k ? profile.cache_type_k + " / " + (profile.cache_type_v || profile.cache_type_k) : "–", "Cache K/V: guarda o que o modelo já leu para não reler"],
      ["Arquivo do modelo", profile.weights || "–", "Os pesos do modelo"],
      ["Limite de raciocínio", isNum(profile.reasoning_budget) ? formatWindow(profile.reasoning_budget) + " tokens" : "–"],
      ["Compactação", isNum(profile.compact_threshold_tokens) ? "em " + formatWindow(profile.compact_threshold_tokens) : "–"],
      ["Especialistas na CPU", profile.moe_offload && isNum(profile.moe_offload.cpu_moe_layers) ? profile.moe_offload.cpu_moe_layers + " camadas" : null, "MoE: camadas de especialistas que rodam na CPU para poupar VRAM"],
      ["Execução", entry.runtime ? [entry.runtime.engine, entry.runtime.variant, entry.runtime.backend].filter(Boolean).join(" · ") : "–", "O motor (runtime) que roda o modelo"],
      ["Pontos de retomada", entry.checkpoints && isNum(entry.checkpoints.ctx_checkpoints) ? entry.checkpoints.ctx_checkpoints + " por sessão" + (entry.checkpoints.runtime_capable ? "" : " (este motor não suporta)") : "–", "Checkpoints: onde a leitura do contexto pode recomeçar"],
      ["Requer", [isNum(c.requiredCommitGiB) ? "memória virtual " + one(c.requiredCommitGiB) + " GiB" : "", isNum(c.requiredPhysicalGiB) ? "RAM " + one(c.requiredPhysicalGiB) + " GiB" : "", isNum(c.requiredVramGiB) ? "VRAM " + one(c.requiredVramGiB) + " GiB" : ""].filter(Boolean).join(" · ") || "–"],
      ["No app", app ? roleNames[app.role] || app.role : "não listado"]
    ].filter(([, value]) => value !== null);
    const tags = [tag(verdict)];
    if (detail.view.publicModel === id) tags.unshift(el("span", { class: "server-tag", text: "Público", title: "O modelo que o servidor carrega no primeiro pedido" }));
    if (entry.capacity && entry.capacity.measured === false) tags.push(el("span", { class: "server-tag", text: "Recursos estimados" }));
    // a quantização e o contexto máximo ficam aqui, no detalhe: o título é só o nome do modelo
    const technical = [model.quantization ? "Quantização " + model.quantization : "", model.maxContext ? "contexto de até " + model.maxContext : ""].filter(Boolean).join(" · ");
    const present = caps ? capabilityNames.filter(([key]) => caps[key]) : [];
    const absent = caps ? capabilityNames.filter(([key]) => !caps[key]).map(([, label]) => label) : [];
    return el("section", { class: "srv-card srv-detail", "aria-label": "Modelo escolhido" },
      el("h2", { class: "srv-detail__name", text: displayName(id) }), technical ? el("p", { class: "srv-note", text: technical }) : null, el("p", { class: "srv-mono", text: id }),
      el("div", { class: "srv-tags" }, ...tags),
      fitLine(verdict) ? el("p", { class: "srv-note", text: fitLine(verdict) }) : null,
      el("dl", { class: "srv-dl" }, ...rows.map(([term, value, why]) => el("div", null, el("dt", { title: why, text: term }), el("dd", { text: value })))),
      el("div", { class: "srv-section__head" }, el("h3", { text: "Habilidades" }), hint(caps ? "declaradas no manifesto" : "")),
      caps ? el("div", null,
        present.length ? el("ul", { class: "srv-caps", "aria-label": "Habilidades do modelo" }, ...present.map(([, label, why]) => el("li", { title: why + " · disponível", text: label }))) : null,
        absent.length ? el("p", { class: "srv-note", text: "Não tem: " + absent.join(", ") }) : null)
        : el("p", { class: "srv-note", text: "O servidor não informou as habilidades deste modelo." }));
  }
  function renderModels() {
    const view = detail.view;
    if (!view.online) { panels.models.replaceChildren(empty("O servidor está desligado: os modelos aparecem quando ele voltar.")); return; }
    const focus = picked && viewModel(picked) ? picked : (lens() || {}).id;
    const list = el("ul", { class: "srv-model-list", "aria-label": "Modelos do servidor" }, ...view.models.map(model => {
      const verdict = fit(model);
      const button = el("button", { type: "button", class: "server-model srv-model", "aria-pressed": String(model.id === focus), "data-key": "model-" + model.id },
        el("span", { class: "server-model__top" }, el("span", { class: "server-model__name", text: displayName(model.id) }), tag(verdict)),
        verdict.text ? el("span", { class: "server-model__note", text: verdict.text }) : null);
      button.addEventListener("click", () => { picked = model.id; render(); });
      return el("li", null, button);
    }));
    const hw = (snap() && snap().hardware) || {};
    const gpu = (hw.gpu_processes || []).slice().sort((a, b) => (b.vram_dedicated_mib || 0) - (a.vram_dedicated_mib || 0));
    const ram = (hw.memory_consumers || []).slice(0, 8);
    const machine = section("Esta máquina", hint(view.monitor ? "" : "sem o monitor, sem leitura dos processos"),
      el("div", { class: "srv-split srv-split--even" },
        el("div", null, el("h3", { class: "srv-sub", text: "Processos na GPU" }), gpu.length ? el("ul", { class: "srv-plain" }, ...gpu.map(p =>
          el("li", null, el("span", { text: plain(p.name) + (p.tool ? " · " + p.tool : "") }), el("span", { class: "srv-num", text: formatMiB(p.vram_dedicated_mib) + (isNum(p.gpu_util) ? " · " + whole(p.gpu_util) + "%" : "") }))))
          : el("p", { class: "srv-note", text: "Nenhum processo relevante está usando a GPU." })),
        el("div", null, el("h3", { class: "srv-sub", text: "Quem ocupa a RAM" }), ram.length ? el("ul", { class: "srv-plain" }, ...ram.map(p =>
          el("li", null, el("span", { text: plain(p.name) + (p.count > 1 ? " ×" + p.count : "") }), el("span", { class: "srv-num", text: formatBytes(p.working_set_bytes) }))))
          : el("p", { class: "srv-note", text: "Sem leitura dos processos." }))));
    const others = ((snap() && snap().sources) || []).flatMap(source => [...(source.models || []).map(m => [source, m, true]), ...(source.library || []).map(m => [source, m, false])]);
    const blocks = [
      el("div", { class: "srv-split" }, section("Modelos", hint(view.models.length + (view.models.length === 1 ? " modelo" : " modelos")), list), modelDetail(focus)),
      machine
    ];
    if (others.length) blocks.push(section("Modelos de outras ferramentas", null, el("ul", { class: "srv-plain" }, ...others.map(([source, m, loaded]) =>
      el("li", null, el("span", { text: m.id + " · " + (source.label || source.kind) }),
        el("span", { class: "srv-num", text: [m.params, m.quantization, isNum(m.context_max) ? formatWindow(m.context_max) : "", loaded ? "carregado" : ""].filter(Boolean).join(" · ") }))))));
    panels.models.replaceChildren(...blocks);
  }

  /* ---- Requisições ---- */
  function renderRequests() {
    const all = requestList();
    const isFailed = r => (isNum(r.status) && r.status >= 400) || r.finish === "error";
    const shown = all.filter(r => filter === "all" || (filter === "failed" ? isFailed(r) : filter === "edge" ? r.via === "edge" : r.via !== "edge"));
    const sum = key => shown.reduce((total, r) => total + (isNum(r[key]) ? r[key] : 0), 0);
    const mean = key => { const values = shown.map(r => r[key]).filter(isNum); return values.length ? values.reduce((a, b) => a + b, 0) / values.length : null; };
    const totals = [["Requisições", whole(shown.length)], ["Falhas", whole(shown.filter(isFailed).length)], ["Entrada", formatCount(sum("prompt_tokens"))],
      ["Cache", formatCount(sum("cached_tokens"))], ["Saída", formatCount(sum("output_tokens"))],
      ["Leitura média", formatSpeed(mean("prompt_tokens_per_second"))],
      ["Geração média", isNum(mean("decode_tokens_per_second")) ? one(mean("decode_tokens_per_second")) + " tokens/s" : "–"]];
    const filters = [["all", "Todas"], ["edge", "Local AI"], ["external", "Externas"], ["failed", "Falhas"]];
    const chips = el("div", { class: "mem-tabs srv-filters", role: "group", "aria-label": "Filtrar requisições" }, ...filters.map(([key, label]) => {
      const chip = el("button", { type: "button", class: "pg-chip mem-tab", "aria-pressed": String(filter === key), "data-key": "filter-" + key, text: label });
      chip.addEventListener("click", () => { filter = key; render(); });
      return chip;
    }));
    panels.requests.replaceChildren(
      section("No período", hint(snap() ? "o que o monitor guarda: até 512 requisições e a última hora" : "as últimas do servidor"),
        el("dl", { class: "srv-totals" }, ...totals.map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value }))))),
      section("Requisições", chips, requestsTable(shown)),
      section("Histórico do servidor e do monitor", null, events((snap() && snap().timeline) || [])));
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
      section("Endereços", hint("para conectar outros clientes a este servidor"), el("ul", { class: "srv-rows" },
        endpoint("OpenAI", ends.openai, "Chat Completions e API Responses; pedem a credencial de inferência"),
        endpoint("Anthropic", ends.anthropic, "Messages, como em ANTHROPIC_BASE_URL; pede a credencial do gateway"),
        endpoint("Controle", ends.control, "status e telemetria, sem credencial"),
        endpoint("Monitor", ends.monitor, "a página de acompanhamento do monitor")),
        el("p", { class: "srv-note", text: "O modelo público é " + (detail.view.publicModel ? displayName(detail.view.publicModel) : "–") + ". As credenciais ficam no Gerenciador de Credenciais do Windows; o app as lê lá e nunca as mostra." }))
    ];
    blocks.push(section("Implantação", null, deployment ? el("dl", { class: "srv-dl" }, ...[
      ["Ambiente", deployment.environment], ["Lançamento", deployment.release], ["Versão", deployment.version || st.version],
      ["Revisão", deployment.commit ? deployment.commit + (deployment.source_dirty ? " (com alterações locais)" : "") : null],
      ["Estado", deployment.status], ["Criada em", deployment.created_utc ? dateTime(deployment.created_utc) : null]
    ].filter(([, v]) => v).map(([term, value]) => el("div", null, el("dt", { text: term }), el("dd", { text: value }))))
      : el("p", { class: "srv-note", text: st.version ? "Versão " + st.version + "; o servidor não informou a implantação." : "O servidor não informou a implantação." })));
    blocks.push(section("Motores de execução", null, runtimes.length ? el("ul", { class: "srv-plain" }, ...runtimes.map(r =>
      el("li", null, el("span", { text: r.id }), el("span", { class: "srv-num", text: [r.engine, r.variant, r.backend, r.commit, r.checkpoint_capable ? "com pontos de retomada" : ""].filter(Boolean).join(" · ") }))))
      : el("p", { class: "srv-note", text: "O servidor não informou os motores de execução." })));
    blocks.push(section("Segurança", null, el("ul", { class: "srv-bullets" },
      el("li", { text: "Esta página só lê: números, nomes de modelos e de programas. As conversas não saem do servidor." }),
      el("li", { text: "Carregar e trocar modelos e iniciar ou encerrar o servidor ficam na bandeja do app." }),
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

  /** O aviso de dados velhos, acima das abas: a leitura falhou, mas ainda há números na tela. */
  const stale = el("p", { class: "srv-stale", role: "status", hidden: "" });
  Object.values(panels)[0].before(stale);
  function renderStale() {
    const old = Boolean(detail) && failingSince !== null;
    stale.hidden = !old;
    if (old) stale.textContent = "Sem resposta do servidor há " + Math.max(1, Math.round((performance.now() - failingSince) / 1000)) + " s: os números podem estar desatualizados.";
  }
  function render() {
    renderStale();
    if (!detail) {
      // antes da primeira leitura: carregando, ou o motivo de não haver nada para mostrar
      foot.textContent = failed ? "Não foi possível ler o servidor agora. A página tenta de novo a cada 2 s." : "Lendo o servidor…";
      panels[current].replaceChildren(empty(failed ? "Sem resposta do servidor. Tentando de novo…" : "Carregando…"));
      return;
    }
    if (pointerDown) return; // não troca o botão debaixo do clique
    const focusedKey = document.activeElement && page.contains(document.activeElement) && document.activeElement.dataset.key;
    const counts = { models: detail.view.models.length, requests: requestList().length };
    page.querySelectorAll("[data-srv-count]").forEach(node => { node.textContent = counts[node.dataset.srvCount] ? String(counts[node.dataset.srvCount]) : ""; });
    ({ overview: renderOverview, models: renderModels, requests: renderRequests, connection: renderConnection })[current]();
    if (focusedKey) { const again = page.querySelector('[data-key="' + focusedKey + '"]'); if (again) again.focus(); }
    foot.textContent = !detail.view.online ? "O servidor não respondeu. A página tenta de novo a cada 2 s."
      : detail.view.monitor ? "Dados do servidor e do monitor, atualizados a cada 2 s." : "Só os dados do servidor: o monitor não respondeu, e a máquina não está sendo medida.";
  }
  function refresh() {
    Api.serverDetail().then(next => { detail = next; failingSince = null; failed = false; render(); }).catch(() => {
      if (failingSince === null) failingSince = performance.now();
      failed = true;
      render();
    });
  }
  function onRoute() {
    const open = typeof activeRoute !== "undefined" && activeRoute === "servidor";
    clearInterval(timer); timer = null;
    if (!open) { picked = null; return; }
    // dados da última visita seriam mostrados como atuais: recomeça em "Carregando…"
    detail = null; failingSince = null; failed = false;
    // A página completa substitui a gaveta, inclusive quando aberta pelo menu do usuário.
    serverPanel.setOpen(false, { remember: false });
    const title = page.querySelector("h1");
    title.tabIndex = -1;
    title.focus({ preventScroll: true });
    lastConnection = "";
    render();
    refresh();
    timer = setInterval(() => { if (document.visibilityState === "visible") refresh(); }, 2000);
  }
  document.addEventListener("ia:route", onRoute);
  document.querySelectorAll("[data-open-server-page]").forEach(button => button.addEventListener("click", () => navigate("servidor")));
  onRoute();
})();
