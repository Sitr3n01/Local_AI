"use strict";
/*
 * O que o painel lateral (servidor.js), a página completa (servidor-pagina.js) e a bandeja
 * (bandeja.js) têm em comum: formatos, nomes, o veredicto "cabe / não cabe", as contas das barras
 * de recursos e a frase do estado. Cada regra mora só aqui (window.ServidorComum).
 *
 * Os números seguem o monitor do servidor: o painel, a página e a bandeja leem o mesmo ServerView
 * (src/server_view.rs, descrito em api.js).
 */
window.ServidorComum = (function () {
  const GiB = 1024 ** 3;
  const isNum = value => typeof value === "number" && Number.isFinite(value);

  /* ---- Formatos ---- */
  /** Uma casa decimal: 7,7. */
  const one = value => isNum(value) ? value.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : "–";
  const whole = value => isNum(value) ? Math.round(value).toLocaleString("pt-BR") : "–";
  /** Uma contagem real de tokens: 1.100, 12 mil, 1,2 mi (milhar de 1000, não de 1024). */
  function formatCount(value) {
    if (!isNum(value)) return "–";
    if (value < 10000) return whole(value);
    if (value < 999500) return whole(value / 1000) + " mil";
    return (value / 1e6).toLocaleString("pt-BR", { maximumFractionDigits: 1 }) + " mi";
  }
  /** Uma janela de contexto, no formato dos degraus: 65536 → "64k", 1048576 → "1M". */
  function formatWindow(value) {
    if (!isNum(value)) return "–";
    if (value < 1000) return String(Math.round(value));
    if (value < 1048576) return (value / 1024).toLocaleString("pt-BR", { maximumFractionDigits: value < 10240 ? 1 : 0 }) + "k";
    return (value / 1048576).toLocaleString("pt-BR", { maximumFractionDigits: 1 }) + "M";
  }
  /** Um degrau de contexto pelo nome: "1024k" vira "1M"; os outros (512k) ficam como estão. */
  function tierLabel(name) {
    const match = /^(\d+)k$/.exec(String(name || ""));
    const size = match ? Number(match[1]) : 0;
    return size >= 1024 && size % 1024 === 0 ? size / 1024 + "M" : name;
  }
  const formatMiB = value => !isNum(value) ? "–" : value >= 1024 ? one(value / 1024) + " GiB" : whole(value) + " MiB";
  const formatBytes = bytes => isNum(bytes) ? (bytes >= GiB ? one(bytes / GiB) + " GiB" : whole(bytes / 1048576) + " MiB") : "–";
  const formatRate = bps => !isNum(bps) ? "–" : bps >= 1048576 ? one(bps / 1048576) + " MB/s" : whole(bps / 1024) + " KB/s";
  const formatSpeed = value => isNum(value) ? whole(value) + " tokens/s" : "–";

  /** Cria um nó. Estilo só pelo CSSOM: a CSP do app (style-src 'self') barra o atributo style. */
  function el(tag, props, ...children) {
    const node = document.createElement(tag);
    if (props) for (const [key, value] of Object.entries(props)) {
      if (value == null) continue;
      if (key === "class") node.className = value;
      else if (key === "text") node.textContent = value;
      else if (key === "style") node.style.cssText = value;
      else node.setAttribute(key, value);
    }
    node.append(...children.filter(child => child != null));
    return node;
  }

  /** O modelo escolhido na caixa de mensagem (ligacao.js), ou `null` fora da janela principal. */
  const composer = () => (typeof selectedModel === "function" && selectedModel()) || null;

  /* ---- Nomes ---- */
  /**
   * O nome do modelo: o que o servidor devolveu em `view.models` (o nome curto do app, com o do
   * manifesto de reserva, ver server_view.rs) ou, sem a leitura, o da lista do menu de modelos.
   */
  function modelName(view, id) {
    if (!id) return "–";
    const fromView = view && view.models && view.models.find(m => m.id === id);
    const fromList = typeof allModels !== "undefined" && allModels.find(m => m.id === id);
    return (fromView && fromView.name) || (fromList && fromList.name) || id;
  }

  /* ---- Veredicto ---- */
  const reasons = {
    insufficient_commit_headroom: "sem folga de memória virtual", insufficient_physical_memory: "sem RAM física suficiente",
    insufficient_vram_budget: "excede o orçamento de VRAM declarado", resource_profile_incomplete: "perfil de recursos incompleto",
    resource_measurement_required: "sem medição de recursos", artifact_missing: "o arquivo do modelo não está no disco",
    artifact_size_mismatch: "o arquivo do modelo tem tamanho diferente do implantado",
    canary_resource_measurement_pending: "medição de recursos pendente (versão de teste)"
  };
  /**
   * Cabe ou não, com as regras do monitor. `tag` é o selo ("Cabe", "Não cabe"); `text` completa o
   * selo sem repeti-lo e lido sozinho também ("margem de 7,7 GiB de RAM agora"); `detail` são os números por trás.
   */
  function fit(model) {
    const c = model.capacity || {};
    if (model.starting) return { tone: "active", tag: "Carregando", text: "", detail: "" };
    if (model.active) return { tone: "active", tag: model.loadedTier ? "Carregado · " + tierLabel(model.loadedTier) : "Carregado", text: "", detail: "" };
    const ram = isNum(c.physicalHeadroomGiB) && isNum(c.requiredPhysicalGiB) ? c.physicalHeadroomGiB - c.requiredPhysicalGiB : null;
    const commit = isNum(c.commitHeadroomGiB) && isNum(c.requiredCommitGiB) ? c.commitHeadroomGiB - c.requiredCommitGiB : null;
    const when = c.reclaimable ? "na troca" : "agora";
    const admitted = model.available ? (model.reason === "canary_resource_measurement_pending" ? model.reason : "fits") : model.reason;
    switch (admitted) {
      case "fits": case "canary_resource_measurement_pending":
        if (ram !== null && (commit === null || ram <= commit)) return { tone: "ok", tag: "Cabe", text: "margem de " + one(ram) + " GiB de RAM " + when, detail: "" };
        if (commit !== null) return { tone: "ok", tag: "Cabe", text: "margem de " + one(commit) + " GiB de memória virtual " + when, detail: "" };
        return { tone: "ok", tag: "Cabe", text: admitted === "fits" ? "" : "admitido sem medição", detail: "" };
      case "insufficient_physical_memory":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(ram === null ? null : -ram) + " GiB de RAM física",
          detail: "pede " + one(c.requiredPhysicalGiB) + " GiB · há " + one(c.physicalHeadroomGiB) + " livres" + (c.reclaimable ? ", já contando o que o modelo carregado devolve" : "") };
      case "insufficient_commit_headroom":
        return { tone: "danger", tag: "Não cabe", text: "Faltam " + one(commit === null ? null : -commit) + " GiB de memória virtual",
          detail: "pede " + one(c.requiredCommitGiB) + " GiB · folga " + one(c.commitHeadroomGiB) + " GiB" };
      case "insufficient_vram_budget":
        return { tone: "danger", tag: "Não cabe", text: "Não cabe na VRAM declarada",
          detail: "pede " + one(c.requiredVramGiB) + " de " + one(c.deviceVramGiB) + " GiB: é o perfil, não o momento" };
      default: {
        const unavailable = String(model.reason || "").startsWith("artifact");
        const unknown = Boolean(model.reason) && !reasons[model.reason]; // o código cru vai no title, não no texto
        return { tone: "danger", tag: unavailable ? "Indisponível" : "Não cabe", text: unknown ? "motivo desconhecido" : reasons[model.reason] || "", detail: "", raw: unknown ? model.reason : "" };
      }
    }
  }
  /** O texto do veredicto com os números por trás, numa linha ("" se não houver). */
  const fitLine = verdict => [verdict.text, verdict.detail].filter(Boolean).join(" · ");

  /* ---- A lente: o modelo que as barras de recursos descrevem ---- */
  const lensWhy = {
    starting: "O modelo que está carregando agora",
    picked: "O modelo que você escolheu na lista",
    composer: "O modelo escolhido na caixa de mensagem",
    loaded: "O modelo que está carregado",
    public: "O modelo que o servidor carrega no primeiro pedido"
  };
  /** Qual modelo a lente mostra: carregando, escolhido na lista, escolhido no compositor, carregado, público. */
  function lens(view, { picked = null, composerId = null } = {}) {
    if (!view || !view.online) return null;
    const known = id => id && view.models.some(m => m.id === id);
    const starting = view.models.find(m => m.starting);
    if (starting) return { id: starting.id, why: "starting" };
    if (known(picked)) return { id: picked, why: "picked" };
    if (known(composerId)) return { id: composerId, why: composerId === view.activeModel ? "loaded" : "composer" };
    if (known(view.activeModel)) return { id: view.activeModel, why: "loaded" };
    if (known(view.publicModel)) return { id: view.publicModel, why: "public" };
    return null;
  }

  /* ---- Recursos ---- */
  /**
   * Os recursos da máquina para o modelo `model` (a lente): o uso de agora e, para um modelo que
   * não está carregado, o que ele somaria. `fill` e `add` são partes de 0 a 1 do total.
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
          : "Com o modelo passa " + one((projected - total) / 1024) + " GiB: pagina pela PCIe e a leitura do contexto fica mais lenta";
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
      list.push({ key: "commit", name: "Memória virtual", amount: one(used), of: one(total), unit: "GiB", fill: used / total, add: add / total, note });
    }
    if (isNum(hw.gpuUtil)) list.push({ key: "gpu", name: "GPU", amount: whole(hw.gpuUtil), of: null, unit: "%", fill: hw.gpuUtil / 100, add: 0, note: hw.gpuName || "" });
    if (isNum(hw.cpuUtil)) list.push({ key: "cpu", name: "CPU", amount: whole(hw.cpuUtil), of: null, unit: "%", fill: hw.cpuUtil / 100, add: 0, note: hw.cpuName || "" });
    return list;
  }
  const amountText = r => r.of ? r.amount + " / " + r.of + " " + r.unit : r.amount + r.unit;

  /* ---- O estado em título e detalhe ---- */
  /**
   * `view` é o ServerView. Na bandeja (`tray: true`) a frase de servidor desligado e a de ocioso
   * são as dela; no app, `selectedName` é o modelo escolhido no compositor (o que carrega no
   * primeiro pedido).
   */
  function phaseText(view, { tray = false, selectedName = null } = {}) {
    if (!view) return ["Sem resposta", "O app não conseguiu ler o estado do servidor."];
    if (!view.online) return ["Servidor desligado", tray ? "O servidor local não está respondendo." : "Inicie o servidor pela bandeja para conversar."];
    const name = id => modelName(view, id);
    const live = view.live;
    const active = view.activeModel ? name(view.activeModel) + (view.loadedTier ? " · contexto " + tierLabel(view.loadedTier) : "") : null;
    switch (view.phase) {
      case "maintenance": return ["Em manutenção", "O servidor está drenando e não aceita pedidos agora."];
      case "loading": {
        const starting = view.models.find(m => m.starting);
        const part = isNum(view.loadProgress) ? " · " + whole(view.loadProgress * 100) + "% na placa" : "";
        return ["Carregando", (starting ? name(starting.id) : "Modelo") + part];
      }
      case "queued": return ["Na fila", view.queue.queued + (view.queue.queued === 1 ? " pedido esperando" : " pedidos esperando") + (view.queue.client ? " · a vaga está com " + view.queue.client : "")];
      case "prompt": return ["Lendo o contexto", live ? name(live.model) : active || ""];
      case "generating": return ["Gerando", [live ? name(live.model) : active, live && isNum(live.tokensPerSecond) ? formatSpeed(live.tokensPerSecond) : null,
        live && isNum(live.outputTokens) ? whole(live.outputTokens) + (isNum(live.maxOutputTokens) ? " de " + whole(live.maxOutputTokens) : "") + " tokens" : null].filter(Boolean).join(" · ")];
      case "busy": return ["Em uso", "A vaga está com " + (view.queue.client || "outro app") + "."];
      default:
        if (active) return ["Pronto", active + " carregado."];
        return ["Ocioso", tray ? "Nenhum modelo carregado. O primeiro pedido carrega um."
          : "Nenhum modelo carregado. " + (selectedName ? "O " + selectedName : "O modelo escolhido") + " carrega no primeiro pedido."];
    }
  }

  return { GiB, isNum, one, whole, formatCount, formatWindow, tierLabel, formatMiB, formatBytes, formatRate, formatSpeed,
    el, composer, modelName, reasons, fit, fitLine, lens, lensWhy, resources, amountText, phaseText };
})();
