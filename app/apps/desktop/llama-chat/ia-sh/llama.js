"use strict";
/*
 * O Local AI dentro do Llama Chat. Roda antes da interface dele (script comum no <head>):
 * - o tema segue o do app (?tema=claro|escuro e as mensagens da janela do app);
 * - a pesquisa na web pelo Exa (MCP direto do navegador) fica na lista, desligada: o interruptor de
 *   Configurações → Chat a liga (decisão do dono, 10/12);
 * - as conversas do Llama Chat (IndexedDB) são copiadas para o conversas.db do app;
 * - a página conta ao app onde a conversa começa (a barra lateral aberta ou fechada), para o
 *   cabeçalho do app ficar no mesmo lugar dos dois lados do seletor Chat | Agente;
 * - o botão de configurações da barra lateral (e o atalho dele) abre o balão de configurações do
 *   app, na parte Chat: os ajustes ficam no app;
 * - a janela do app pode começar uma conversa nova, pôr o cursor na caixa de texto, ligar ou
 *   desligar a pesquisa na web e recarregar a página;
 * - enquanto um pedido de chat está em andamento, a página pergunta ao servidor local o que ele
 *   espera (a fila, a carga do modelo, o degrau de contexto que o servidor sobe) e conta à janela
 *   do app, que mostra no cabeçalho; e avisa quando a pesquisa na web saiu do pedido porque o
 *   modelo não usa ferramentas;
 * - o "Pular o raciocínio" só aparece quando o servidor diz que o modelo de chat o aceita
 *   (`html[data-ia-sh-pular-raciocinio]`, pelo `/props` e pelo estado do pedido);
 * - uma recusa por falta de memória ganha, no diálogo de erro, o "Tentar com <degrau>": o clique
 *   fecha o diálogo e aciona o "Gerar de novo" da própria interface, e só esse pedido leva o
 *   degrau (cabeçalho `x-ia-sh-degrau`), sem gravar a mensagem de novo;
 * - o que não funciona aqui sai da vista: a parte Voz dos ajustes, o microfone e os ajustes das
 *   @-menções a arquivos (as ferramentas do servidor ficam desligadas), e os seis campos de
 *   amostragem que o app manda por cima (uma linha diz que ficam em Modelos e agentes).
 *
 * Com ?ajustes=1, é a cópia que fica no balão das configurações do app (Chat): só as opções de
 * uma parte dos ajustes por vez, sem a barra lateral, o título e a lista de partes (as partes
 * viram abas do app). Ela não copia conversas e não mexe no tema guardado.
 */
(() => {
  const CONFIG_KEY = "LlamaUi.config";
  const MODE_KEY = "mode-watcher-mode";
  const SYNCED_KEY = "IaSh.copiadas"; // id da conversa -> a marca do que já foi copiado
  const SYNC_EVERY_MS = 4000;
  const EXA = { enabled: true, id: "ia-sh-exa", url: "https://mcp.exa.ai/mcp", useProxy: false };
  const settingsOnly = new URLSearchParams(location.search).get("ajustes") === "1";
  const sidebarParam = new URLSearchParams(location.search).get("barra");
  let desiredSidebar = sidebarParam === "aberta" ? true : sidebarParam === "recolhida" ? false : null;
  let sidebarApplying = false;
  let enterTimer;
  if (!settingsOnly && desiredSidebar !== null) {
    document.documentElement.dataset.sidebarExpanded = String(desiredSidebar);
    try { localStorage.setItem("LlamaUi.sidebarExpanded", String(desiredSidebar)); } catch { /* segue sem lembrar */ }
  }
  let appTheme = new URLSearchParams(location.search).get("tema") || "claro";
  let bridge;
  const stateBridge = () => bridge || (bridge = import("./estado.js").catch(error => { bridge = null; throw error; }));
  async function refreshSettings(model = false) {
    try {
      // Uma cópia de ajustes aberta antes da troca de tema pode ter salvo o tema antigo.
      applyTheme(appTheme, true);
      const state = await stateBridge();
      state.readSettings();
      if (model) await state.readModel();
      tellApp({ tipo: "pronto", hash: location.hash, pesquisa: searchOn() });
    } catch {
      tellApp({ tipo: "aviso", texto: "Não foi possível atualizar os ajustes do chat. Tente abrir o chat novamente." });
    }
  }
  if (settingsOnly) document.documentElement.setAttribute("data-ia-sh-ajustes", "");

  function readJson(key, fallback) {
    try { const value = JSON.parse(localStorage.getItem(key)); return value && typeof value === "object" ? value : fallback; }
    catch { return fallback; }
  }
  function writeJson(key, value) {
    try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* cheio ou bloqueado: segue sem gravar */ }
  }

  /* ---- Tema ---- */
  function applyTheme(name, live) {
    appTheme = name === "escuro" ? "escuro" : "claro";
    const theme = name === "escuro" ? "dark" : "light";
    // a cópia dos ajustes só pinta: gravar aqui avisaria a outra cópia de uma mudança que não houve
    if (!settingsOnly) {
      const config = readJson(CONFIG_KEY, {});
      if (config.theme !== theme) { config.theme = theme; writeJson(CONFIG_KEY, config); }
      try { localStorage.setItem(MODE_KEY, theme); } catch { /* idem */ }
    }
    if (live || settingsOnly) {
      document.documentElement.classList.toggle("dark", theme === "dark");
      document.documentElement.style.colorScheme = theme;
    }
  }

  /* ---- A pesquisa na web: desligada até o dono ligar (decisão do dono, 10/12) ----
     Ligada, as perguntas saem para o Exa. Na primeira visita ele entra na lista, desligado. A 1.1.0 e a
     1.1.1 o ligavam sem perguntar: ele desliga uma vez, a não ser que o interruptor do app o tenha ligado. */
  const SEARCH_CHOSEN_KEY = "IaSh.pesquisaEscolhida";
  const SEARCH_RESET_KEY = "IaSh.pesquisaDesligadaPorPadrao";
  if (localStorage.getItem(CONFIG_KEY) === null) {
    writeJson(CONFIG_KEY, { enableMcp: true, mcpServers: JSON.stringify([{ ...EXA, enabled: false }]) });
  } else if (localStorage.getItem(SEARCH_RESET_KEY) === null && localStorage.getItem(SEARCH_CHOSEN_KEY) === null) {
    const config = readJson(CONFIG_KEY, {});
    const list = servers(config);
    const exa = list.find(s => s.id === EXA.id);
    if (exa && exa.enabled !== false) {
      exa.enabled = false;
      config.mcpServers = JSON.stringify(list);
      writeJson(CONFIG_KEY, config);
    }
  }
  try { localStorage.setItem(SEARCH_RESET_KEY, "1"); } catch { /* segue sem lembrar */ }
  const tema = new URLSearchParams(location.search).get("tema");
  if (tema === "claro" || tema === "escuro") applyTheme(tema, false);

  /* ---- A pesquisa na web: o Exa entre os servidores MCP ---- */
  function servers(config) {
    try { const list = JSON.parse(config.mcpServers || "[]"); return Array.isArray(list) ? list : []; } catch { return []; }
  }
  function searchOn() {
    const config = readJson(CONFIG_KEY, {});
    const exa = servers(config).find(s => s.id === EXA.id || s.url === EXA.url);
    return config.enableMcp !== false && Boolean(exa) && exa.enabled !== false;
  }
  function setSearch(on) {
    try { localStorage.setItem(SEARCH_CHOSEN_KEY, on ? "ligada" : "desligada"); } catch { /* segue sem lembrar */ }
    const config = readJson(CONFIG_KEY, {});
    const list = servers(config);
    const exa = list.find(s => s.id === EXA.id || s.url === EXA.url);
    if (exa) exa.enabled = Boolean(on); else if (on) list.push({ ...EXA });
    if (on) config.enableMcp = true;
    config.mcpServers = JSON.stringify(list);
    writeJson(CONFIG_KEY, config);
    refreshSettings();
  }

  /* ---- Mensagens com a janela do app ---- */
  function tellApp(message) {
    if (window.parent !== window) window.parent.postMessage({ fonte: "llama-chat", ...message }, "*");
  }
  function focusComposer() {
    const input = document.querySelector('form [contenteditable="true"], form textarea');
    if (input) input.focus();
  }
  async function applySidebar(expanded) {
    if (settingsOnly) return;
    desiredSidebar = Boolean(expanded);
    document.documentElement.dataset.sidebarExpanded = String(desiredSidebar);
    if (sidebarApplying) return;
    sidebarApplying = true;
    try {
      const state = await stateBridge();
      state.setSidebar(desiredSidebar);
    } finally {
      requestAnimationFrame(() => { sidebarApplying = false; reportEdge(); });
    }
  }
  window.addEventListener("message", event => {
    if (event.source !== window.parent || !event.data || typeof event.data !== "object") return;
    const { tipo } = event.data;
    if (tipo === "tema") {
      applyTheme(event.data.tema, true);
      placeThemeButton();
      document.documentElement.dataset.reduceMotion = String(Boolean(event.data.reduzirMovimento));
      if (typeof event.data.enviarComEnter === "boolean") {
        stateBridge().then(state => state.setSendOnEnter(event.data.enviarComEnter)).catch(() => {
          tellApp({ tipo: "aviso", texto: "Não foi possível atualizar o atalho de envio do chat." });
        });
      }
    }
    else if (tipo === "nova") { location.hash = "#/"; setTimeout(focusComposer, 150); }
    else if (tipo === "foco") focusComposer();
    else if (tipo === "barra-definir") applySidebar(event.data.aberta);
    else if (tipo === "apresentar") {
      clearTimeout(enterTimer);
      delete document.documentElement.dataset.surfaceEnter;
      if (document.documentElement.dataset.reduceMotion !== "true" && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
        requestAnimationFrame(() => {
          document.documentElement.dataset.surfaceEnter = "chat";
          enterTimer = setTimeout(() => { delete document.documentElement.dataset.surfaceEnter; }, 220);
        });
      }
    }
    else if (tipo === "pesquisa") setSearch(event.data.ligada);
    else if (tipo === "recarregar") {
      if (event.data.modelo) toolsWarned = false; // outro modelo: o aviso das ferramentas vale de novo
      refreshSettings(Boolean(event.data.modelo));
    }
  });
  // os ajustes do Llama Chat (#/settings) moram no balão do app: a conversa fica onde estava.
  // Aberto já nos ajustes (um endereço guardado), volta à conversa sem abrir o balão.
  if (!settingsOnly && location.hash.startsWith("#/settings")) history.replaceState(null, "", "#/");
  let lastHash = location.hash;
  window.addEventListener("hashchange", () => {
    if (!settingsOnly && location.hash.startsWith("#/settings")) {
      location.replace(lastHash || "#/");
      tellApp({ tipo: "configuracoes" });
      return;
    }
    lastHash = location.hash;
    tellApp({ tipo: "rota", hash: location.hash });
  });
  /** O botão de configurações da barra lateral (o rótulo fica num span; o botão leva também o atalho). */
  function isSettingsButton(button) {
    return [...button.querySelectorAll("span")].some(span => {
      const text = span.textContent.trim();
      return text === "Configurações" || text === "Settings";
    });
  }
  if (!settingsOnly) {
    document.addEventListener("click", event => {
      const button = event.target.closest && event.target.closest("aside button");
      if (!button || !isSettingsButton(button)) return;
      event.preventDefault(); event.stopPropagation();
      tellApp({ tipo: "configuracoes" });
    }, true);
  }
  /* ---- O tema do app, na barra lateral (pedido do dono, 10/12) ----
     No Chat, a barra do app (com o botão de tema no rodapé) dá lugar à do Llama Chat: o mesmo botão
     fica ao lado de "Configurações". O app troca o tema, grava e o devolve pela mensagem "tema". */
  const SVG_NS = "http://www.w3.org/2000/svg";
  function svgNode(name, attributes) {
    const node = document.createElementNS(SVG_NS, name);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    return node;
  }
  /** Lua no claro (vai para o escuro) e sol no escuro, como o botão do app. */
  function themeIcon(dark) {
    const svg = svgNode("svg", { viewBox: "0 0 24 24", "aria-hidden": "true" });
    if (dark) {
      svg.append(svgNode("circle", { cx: "12", cy: "12", r: "4" }),
        svgNode("path", { d: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" }));
    } else {
      svg.append(svgNode("path", { d: "M20.9 13A9 9 0 0 1 11 3.1 9 9 0 1 0 20.9 13Z" }));
    }
    return svg;
  }
  function placeThemeButton() {
    if (settingsOnly || window.parent === window) return;
    const settings = [...document.querySelectorAll("aside button")].find(isSettingsButton);
    if (!settings || !settings.parentElement) return;
    const row = settings.parentElement;
    let button = row.querySelector(":scope > [data-ia-sh-tema]");
    if (!button) {
      button = document.createElement("button");
      button.type = "button";
      button.setAttribute("data-ia-sh-tema", "");
      button.addEventListener("click", () => tellApp({ tipo: "tema-alternar" }));
      row.setAttribute("data-ia-sh-rodape", "");
      row.append(button);
    }
    const dark = appTheme === "escuro";
    if (button.dataset.escuro === String(dark)) return;
    button.dataset.escuro = String(dark);
    button.replaceChildren(themeIcon(dark));
    const label = dark ? "Usar tema claro" : "Usar tema escuro";
    button.setAttribute("aria-label", label);
    button.title = label;
  }
  // pronto: a janela do app responde com o tema de agora (o ?tema= do endereço pode ser velho
  // depois de um recarregar) e fica sabendo se a pesquisa na web está ligada
  window.addEventListener("DOMContentLoaded", () => tellApp({ tipo: "pronto", hash: location.hash, pesquisa: searchOn() }));
  // desenhado: a tela já existe (a barra lateral), e o app tira o "Abrindo o chat…" de cima dela.
  // Um MutationObserver, não requestAnimationFrame, que para com a janela fora da vista.
  if (!settingsOnly) {
    const drawn = () => {
      if (!document.querySelector("aside")) return false;
      tellApp({ tipo: "desenhado" });
      return true;
    };
    if (!drawn()) {
      const watcher = new MutationObserver(() => { if (drawn()) watcher.disconnect(); });
      watcher.observe(document.documentElement, { childList: true, subtree: true });
    }
  }
  // os ajustes mudaram na outra cópia (o balão das configurações): o app pede para reler ao fechar
  window.addEventListener("storage", event => {
    if (!settingsOnly && event.key === CONFIG_KEY) tellApp({ tipo: "ajustes-mudaram" });
  });

  /* ---- O pedido de chat em andamento: a linha de estado e as ferramentas que saíram ---- */
  const nativeFetch = window.fetch.bind(window);
  let statusTimer = null;
  let toolsWarned = false;
  let refusedFits = null; // o degrau que cabe, dito pela última recusa por memória
  let retryTier = null; // o degrau do "Tentar com", só para o próximo pedido de chat
  let retryTimer = null;
  const TIER = /^\d+k$/;
  /** O botão "Pular o raciocínio" só vale com um servidor que sabe pular (o app diz). */
  function markSkip(on) {
    document.documentElement.toggleAttribute("data-ia-sh-pular-raciocinio", on === true);
  }
  function isProps(input, init) {
    try {
      const url = new URL(typeof input === "string" || input instanceof URL ? input : input.url, location.href);
      const method = String((init && init.method) || (input instanceof Request ? input.method : "GET")).toUpperCase();
      return method === "GET" && url.origin === location.origin && url.pathname === "/props";
    } catch { return false; }
  }
  function isChatRequest(input, init) {
    try {
      const url = new URL(typeof input === "string" || input instanceof URL ? input : input.url, location.href);
      const method = String((init && init.method) || (input instanceof Request ? input.method : "GET")).toUpperCase();
      return method === "POST" && url.origin === location.origin && url.pathname === "/v1/chat/completions";
    } catch { return false; }
  }
  /** Pergunta a cada segundo enquanto o servidor local diz que há pedido em andamento. */
  function followStatus() {
    if (statusTimer !== null) return;
    let seenActive = false;
    let misses = 0;
    let last = "";
    const tick = async () => {
      let state = null;
      try {
        const response = await nativeFetch("./ia-sh/estado", { cache: "no-store" });
        if (response.ok) state = await response.json();
      } catch { /* sem o app agora */ }
      const active = Boolean(state && state.ativo);
      if (state) markSkip(state.pularRaciocinio);
      const message = {
        tipo: "estado", ativo: active, fila: active ? state.fila ?? null : null, linha: active ? state.linha ?? null : null,
        contexto: active && typeof state.contexto === "string" && TIER.test(state.contexto) ? state.contexto : null
      };
      const key = JSON.stringify(message);
      if (key !== last) { last = key; tellApp(message); }
      if (active) seenActive = true; else misses += 1;
      // o pedido pode ainda não ter chegado ao servidor na primeira pergunta: espera umas voltas
      statusTimer = !active && (seenActive || misses >= 3) ? null : setTimeout(tick, 1000);
    };
    statusTimer = setTimeout(tick, 250);
  }
  /** O modelo não usa ferramentas: a pesquisa na web ficou de fora (uma vez por modelo). */
  function warnToolsDropped() {
    if (toolsWarned || !searchOn()) return;
    toolsWarned = true;
    tellApp({ tipo: "aviso", texto: "A pesquisa na web não valeu nesta resposta: o modelo de chat não usa ferramentas. Veja Configurações → Chat." });
  }
  /** Rótulo de um degrau, como no app: `1024k` vira `1M`. */
  function tierLabel(name) {
    const size = Number(name.slice(0, -1));
    return size >= 1024 && size % 1024 === 0 ? size / 1024 + "M" : name;
  }
  /** Põe o degrau do "Tentar com" só neste pedido (e o tira: o próximo volta ao do app). */
  function withRetryTier(input, init) {
    if (!retryTier) return init;
    const headers = new Headers((init && init.headers) || (input instanceof Request ? input.headers : undefined));
    headers.set("x-ia-sh-degrau", retryTier);
    retryTier = null;
    clearTimeout(retryTimer);
    return { ...(init || {}), headers };
  }
  /** O diálogo de erro de uma recusa por memória ganha o botão "Tentar com <degrau>". */
  function offerRetry() {
    if (!refusedFits) return;
    for (const text of document.querySelectorAll('[role="alertdialog"] p.font-medium')) {
      if (!text.textContent.trim().startsWith("Não cabe agora.")) continue;
      const footer = text.closest('[role="alertdialog"]').querySelector('[data-slot="alert-dialog-footer"]');
      const close = footer && footer.querySelector("button");
      if (!close || footer.querySelector("[data-ia-sh-tentar]")) continue;
      const tier = refusedFits;
      const retry = close.cloneNode(false);
      retry.removeAttribute("id");
      retry.setAttribute("data-ia-sh-tentar", "");
      retry.textContent = "Tentar com " + tierLabel(tier);
      retry.addEventListener("click", () => {
        const regenerate = [...document.querySelectorAll('button[aria-label="Gerar de novo"], button[aria-label="Regenerate"]')].pop();
        close.click();
        if (!regenerate) { tellApp({ tipo: "aviso", texto: "Não foi possível repetir a resposta. Use Gerar de novo." }); return; }
        retryTier = tier;
        // sem pedido a caminho em poucos segundos, o degrau não fica para uma resposta futura
        clearTimeout(retryTimer);
        retryTimer = setTimeout(() => { retryTier = null; }, 4000);
        setTimeout(() => regenerate.click(), 150);
      });
      close.before(retry);
    }
  }
  if (!settingsOnly) {
    window.fetch = function (input, init) {
      if (isProps(input, init)) {
        return nativeFetch(input, init).then(response => {
          if (response.ok) response.clone().json().then(props => markSkip(props && props.ia_sh && props.ia_sh.pularRaciocinio), () => {});
          return response;
        });
      }
      if (!isChatRequest(input, init)) return nativeFetch(input, init);
      followStatus();
      return nativeFetch(input, withRetryTier(input, init)).then(response => {
        if (response.headers.get("x-ia-sh-sem-ferramentas") === "1") warnToolsDropped();
        const fits = response.headers.get("x-ia-sh-tentar-com");
        refusedFits = !response.ok && fits && TIER.test(fits) ? fits : null;
        return response;
      });
    };
  }

  /* ---- A cópia dos ajustes: as partes viram abas do app, e a altura acompanha o conteúdo ---- */
  if (settingsOnly) {
    // a parte Voz não tem o que ligar aqui: sem áudio no servidor, ela não vira aba
    const sections = () => [...document.querySelectorAll("[class*='settings-tabs-top'] nav button")]
      .filter(button => !["Voz", "Voice"].includes(button.textContent.trim()));
    let lastNames = "";
    let lastHeight = 0;
    const report = () => {
      const buttons = sections();
      const names = buttons.map(b => b.textContent.trim());
      const current = buttons.findIndex(b => b.getAttribute("aria-current") === "page" || b.getAttribute("data-state") === "active" || b.getAttribute("aria-selected") === "true");
      const key = names.join("|") + "#" + current;
      if (names.length && key !== lastNames) { lastNames = key; tellApp({ tipo: "secoes", nomes: names, atual: Math.max(0, current) }); }
      const root = document.querySelector("[class*='settings-tabs-top']");
      const height = Math.ceil(root ? root.scrollHeight : document.documentElement.scrollHeight);
      if (Math.abs(height - lastHeight) > 1) { lastHeight = height; tellApp({ tipo: "altura", px: height }); }
    };
    window.addEventListener("message", event => {
      if (event.source !== window.parent || !event.data || event.data.tipo !== "secao") return;
      const button = sections()[event.data.indice];
      if (button) { button.click(); setTimeout(report, 60); }
    });
    // um temporizador, não requestAnimationFrame: este para quando a janela não está à vista
    let queued = false;
    new MutationObserver(() => { if (!queued) { queued = true; setTimeout(() => { queued = false; report(); }, 60); } })
      .observe(document.documentElement, { childList: true, subtree: true, attributes: true });
    window.addEventListener("load", report);
  }

  /* ---- Onde a conversa começa, e o botão de configurações que sai ---- */
  let lastEdge = null;
  let lastExpanded = null;
  let watched = null;
  let watchedAside = null;
  function reportEdge() {
    const aside = document.querySelector("aside");
    if (!aside || settingsOnly) return;
    const column = [...aside.parentElement.children].find(c => c !== aside && c.tagName === "DIV");
    aside.parentElement.setAttribute("data-ia-sh-layout", "");
    if (column) column.setAttribute("data-ia-sh-conversa", "");
    // `sidebar-surface` também aparece no hover; `is-expanded` é a abertura fixada. Medir o
    // botão confundia esses estados e o seletor do pai acabava tapando o botão de reabrir.
    const expanded = aside.classList.contains("is-expanded");
    if (desiredSidebar !== null && expanded !== desiredSidebar && !sidebarApplying) applySidebar(desiredSidebar);
    const edge = desiredSidebar === false ? 0 : Math.round(aside.getBoundingClientRect().right);
    if (edge !== lastEdge || expanded !== lastExpanded) {
      lastEdge = edge;
      lastExpanded = expanded;
      tellApp({ tipo: "barra", borda: edge, aberta: expanded });
    }
    if (column && watched !== column) { watched = column; edgeObserver.observe(column); }
    if (watchedAside !== aside) {
      watchedAside = aside;
      edgeObserver.observe(aside);
      sidebarObserver.disconnect();
      sidebarObserver.observe(aside, { attributes: true, attributeFilter: ["class"] });
    }
  }
  const edgeObserver = new ResizeObserver(reportEdge);
  const sidebarObserver = new MutationObserver(reportEdge);
  let lastModal = null;
  /** O fundo do diálogo do iframe também precisa alcançar os controles externos do app. */
  function reportModal() {
    if (settingsOnly) return;
    const open = [...document.querySelectorAll('[data-slot="dialog-overlay"], [data-slot="alert-dialog-overlay"]')]
      .some(overlay => overlay.getClientRects().length && getComputedStyle(overlay).visibility !== "hidden");
    if (open === lastModal) return;
    lastModal = open;
    tellApp({ tipo: "modal", aberto: open });
  }
  window.addEventListener("load", reportModal);
  function hide(element) {
    if (element && !element.hasAttribute("data-ia-sh-escondido")) element.setAttribute("data-ia-sh-escondido", "");
  }
  /** A amostragem que o app manda e que vale no lugar da do corpo (`sampling_header` em profiles.rs). */
  const SAMPLING_FROM_APP = ["temperature", "top_k", "top_p", "min_p", "repeat_penalty", "presence_penalty"];
  /** Uma linha, no lugar dos campos escondidos, diz onde eles ficam. */
  function pointToModelSettings(field) {
    const previous = field.previousElementSibling;
    if (previous?.hasAttribute("data-ia-sh-nota")) return;
    const note = document.createElement("p");
    note.setAttribute("data-ia-sh-nota", "");
    note.className = "text-caption text-muted-foreground"; // o mesmo das ajudas dos ajustes
    note.textContent = "Temperatura, Top K, Top P, Min P e as penalidades de repetição e de presença ficam "
      + "em Modelos e agentes, nos ajustes de cada modelo.";
    field.before(note);
  }
  /** O que é do app sai dos ajustes do Llama Chat: o tema (é o do app) e a chave (o servidor local
   *  do app cuida dela). */
  function hideSettingsButton() {
    // As opções do roteador do llama-server e do seletor de modelos dele não existem aqui; nem a
    // voz (o microfone) e as @-menções a arquivos, que pedem o servidor com áudio e com --tools.
    for (const id of ["showModelsManager", "enableDiscoverModels", "useHuggingFaceHub", "alwaysShowSidebarOnDesktop",
      "showModelCapabilitiesInSelector", "showModelOrgName", "showModelOrgNameOnMobile", "groupModelsByFamily",
      "autoMicOnEmpty", "mentionSearchMaxDepth", "showFullPathInMentions", "sendOnEnter"]) {
      hide(document.getElementById(id)?.closest(".space-y-2"));
    }
    // Estes seis o app manda pelo cabeçalho com `apply=override`, e o edge descarta os do corpo
    // (decisão do dono, 05/12: escondê-los). O resto da aba chega ao llama-server.
    for (const id of SAMPLING_FROM_APP) {
      const field = document.getElementById(id)?.closest(".space-y-2");
      hide(field);
      if (id === SAMPLING_FROM_APP[0] && field) pointToModelSettings(field);
    }
    for (const label of document.querySelectorAll("label")) {
      const text = label.textContent.trim();
      if (text === "Tema" || text === "Theme" || text === "API Key") hide(label.closest(".space-y-2"));
    }
  }
  let pending = false;
  new MutationObserver(() => {
    // O bloqueio externo acompanha o diálogo antes da pintura, mesmo com a janela em segundo plano.
    reportModal();
    if (pending) return;
    pending = true;
    requestAnimationFrame(() => { pending = false; hideSettingsButton(); reportEdge(); offerRetry(); placeThemeButton(); });
  }).observe(document.documentElement, { childList: true, subtree: true,
    attributes: true, attributeFilter: ["data-state", "open", "hidden"] });
  // o painel que aparece ao passar o mouse muda uma variável no estilo do <html>
  new MutationObserver(reportEdge).observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
  window.addEventListener("resize", reportEdge);

  /* ---- Cópia das conversas para o conversas.db ---- */
  function request(r) {
    return new Promise((resolve, reject) => { r.onsuccess = () => resolve(r.result); r.onerror = () => reject(r.error); });
  }
  async function openDb() {
    // abrir um banco que não existe o criaria vazio, antes do Llama Chat: só abre o que já existe
    const known = indexedDB.databases ? await indexedDB.databases() : [];
    if (!known.some(db => db.name === "LlamaUi")) return null;
    const db = await request(indexedDB.open("LlamaUi"));
    // o Llama Chat pode precisar atualizar o banco: a cópia sai do caminho
    db.onversionchange = () => db.close();
    return db;
  }
  /** O ramo que a conversa mostra agora: do nó atual até a raiz, na ordem. */
  function currentBranch(conversation, messages) {
    const byId = new Map(messages.map(m => [m.id, m]));
    const branch = [];
    const seen = new Set();
    let node = byId.get(conversation.currNode);
    while (node && !seen.has(node.id)) { seen.add(node.id); branch.push(node); node = byId.get(node.parent); }
    return branch.reverse();
  }
  /** Só o que o usuário e o assistente disseram: ferramentas, raciocínio e sistema ficam fora. */
  function spoken(branch) {
    const out = [];
    for (const m of branch) {
      if ((m.role !== "user" && m.role !== "assistant") || m.type === "root") continue;
      const text = typeof m.content === "string" ? m.content : "";
      if (!text.trim()) continue;
      const last = out[out.length - 1];
      // as falas do assistente entre ferramentas viram uma resposta só
      if (m.role === "assistant" && last && last.role === "assistant") { last.content += "\n\n" + text; continue; }
      out.push({ role: m.role, content: text, createdAt: Number(m.timestamp) || 0 });
    }
    return out;
  }
  let syncing = false;
  async function sync() {
    if (syncing) return;
    syncing = true;
    let db = null;
    try {
      db = await openDb();
      if (!db) return;
      const tx = db.transaction(["conversations", "messages"], "readonly");
      const conversations = await request(tx.objectStore("conversations").getAll());
      const copied = readJson(SYNCED_KEY, {});
      // A conversa não muda o lastModified quando a resposta termina: a marca leva também a fala
      // atual e o tamanho do texto dela (a resposta cresce enquanto chega).
      const allMessages = tx.objectStore("messages");
      const marks = new Map();
      for (const c of conversations) {
        const node = c.currNode ? await request(allMessages.get(c.currNode)) : null;
        const size = node && typeof node.content === "string" ? node.content.length : 0;
        marks.set(c.id, `${c.lastModified}:${c.currNode}:${size}`);
      }
      const changed = conversations.filter(c => copied[c.id] !== marks.get(c.id));
      const present = new Set(conversations.map(c => c.id));
      const deleted = Object.keys(copied).filter(id => !present.has(id));
      if (!changed.length && !deleted.length) return;
      const index = tx.objectStore("messages").index("convId");
      const conversas = [];
      for (const c of changed) {
        const messages = await request(index.getAll(c.id));
        const branch = currentBranch(c, messages);
        const falas = spoken(branch);
        if (!falas.length) continue; // conversa vazia: só entra quando tiver o que guardar
        const model = [...branch].reverse().find(m => m.role === "assistant" && m.model);
        conversas.push({
          id: c.id, titulo: String(c.name || ""), modelo: model ? String(model.model) : null,
          criadaEm: falas[0].createdAt || Number(c.lastModified) || Date.now(),
          atualizadaEm: Number(c.lastModified) || Date.now(), falas
        });
      }
      db.close(); db = null;
      if (!conversas.length && !deleted.length) return;
      const response = await fetch("./ia-sh/conversas", {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ conversas, apagadas: deleted })
      });
      if (!response.ok) return; // tenta de novo na próxima volta
      const saved = readJson(SYNCED_KEY, {});
      for (const c of changed) if (conversas.some(x => x.id === c.id)) saved[c.id] = marks.get(c.id);
      for (const id of deleted) delete saved[id];
      writeJson(SYNCED_KEY, saved);
    } catch {
      // sem o banco ou sem o app agora: a próxima volta tenta de novo
    } finally {
      if (db) db.close();
      syncing = false;
    }
  }
  if (settingsOnly) return; // a cópia dos ajustes não copia conversas
  setInterval(sync, SYNC_EVERY_MS);
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") sync(); });
  window.addEventListener("load", () => setTimeout(sync, 1500));
})();
