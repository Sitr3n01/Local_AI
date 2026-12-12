"use strict";
/*
 * O Local AI dentro do Llama Chat. Roda antes da interface dele (script comum no <head>):
 * - o tema segue o do app (?tema=claro|escuro e as mensagens da janela do app) e volta a ele se o
 *   Llama Chat trocar a classe sozinho;
 * - a pesquisa na web pelo Exa (MCP direto do navegador) fica na lista, desligada: o interruptor de
 *   Configurações → Chat a liga (decisão do dono, 10/12);
 * - as conversas do Llama Chat (IndexedDB) são copiadas para o conversas.db do app;
 * - a página conta ao app onde a conversa começa (a barra lateral aberta ou fechada), para o
 *   cabeçalho do app ficar no mesmo lugar dos dois lados do seletor Chat | Agente;
 * - o botão de configurações da barra lateral (e o atalho dele) abre o balão de configurações do
 *   app, na parte Chat: os ajustes ficam no app;
 * - o botão do modelo fica na barra de ações do compositor, onde ficava o seletor do Llama Chat
 *   (que fica escondido): o clique manda `menu`/`modelo` com o retângulo do botão, e o app abre o
 *   menu de modelos dele ali. O app diz o nome (`modelo`: nome do escolhido e o mapa id -> nome), e
 *   o selo de modelo debaixo de cada resposta mostra esse nome (o id fica na dica);
 * - o título da conversa de agora vai ao app (`titulo`; null numa conversa nova ou vazia) para o
 *   cabeçalho dele; os itens da lista de conversas ganham a dica com o nome inteiro;
 * - a barra lateral tem a forma da do app: "Nova conversa" com o ícone do app e a dica "Ctrl K"
 *   (o Ctrl+K começa uma conversa nova, no lugar da busca do Llama Chat) e o rodapé do app (a
 *   inicial e o nome do usuário, que abrem o menu do usuário no app; configurações; tema). O
 *   nome vem do app (`perfil`);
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
 *   amostragem que o app manda por cima (uma linha diz que ficam em Modelos e agentes);
 * - no campo Mensagem de sistema dos ajustes, uma linha (`data-ia-sh-nota="personalizacao"`) diz
 *   que o "Sobre você" de Personalização entra antes dela, se "Usar no chat" estiver ligado.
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

  // O tema é sempre o do app. Carregado escondido, o Llama Chat relê o que guardou na carga ao
  // aparecer e trocaria a classe de volta: aqui ela volta ao tema que o app mandou por último.
  new MutationObserver(() => {
    if (document.documentElement.classList.contains("dark") !== (appTheme === "escuro")) applyTheme(appTheme, true);
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });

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
  // A instrução do título ficou em português (chat_ui.rs, 10/12). Guardada, a padrão antiga em
  // inglês sai e vale a nova; uma instrução escrita pelo dono fica como está.
  const TITLE_PROMPT_EN = "Based on the following interaction, generate a short, concise title (maximum 6-8 words) that captures the main topic. Return ONLY the title text, nothing else. Do not use quotes.\n\nUser: {{USER}}\n\nAssistant: {{ASSISTANT}}\n\nTitle:";
  {
    const config = readJson(CONFIG_KEY, null);
    if (config && config.titleGenerationPrompt === TITLE_PROMPT_EN) {
      delete config.titleGenerationPrompt;
      writeJson(CONFIG_KEY, config);
    }
  }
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
  function newConversation() { location.hash = "#/"; setTimeout(focusComposer, 150); }
  // Ctrl+K começa uma conversa nova, como no app (na fase de captura: o Llama Chat o usa para a
  // busca, e o atalho do app vale igual nos dois modos). Shift ou Alt deixam o atalho em paz.
  if (!settingsOnly) {
    window.addEventListener("keydown", event => {
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey || String(event.key).toLowerCase() !== "k") return;
      event.preventDefault(); event.stopImmediatePropagation();
      newConversation();
    }, true);
    // Ctrl+, abre as configurações do app, não os ajustes do próprio Llama Chat (mesma regra).
    window.addEventListener("keydown", event => {
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey || event.key !== ",") return;
      event.preventDefault(); event.stopImmediatePropagation();
      tellApp({ tipo: "configuracoes", pagina: "geral" });
    }, true);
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
      placeFooter();
      document.documentElement.dataset.reduceMotion = String(Boolean(event.data.reduzirMovimento));
      if (typeof event.data.enviarComEnter === "boolean") {
        stateBridge().then(state => state.setSendOnEnter(event.data.enviarComEnter)).catch(() => {
          tellApp({ tipo: "aviso", texto: "Não foi possível atualizar o atalho de envio do chat." });
        });
      }
    }
    else if (tipo === "nova") newConversation();
    else if (tipo === "modelo") applyModel(event.data);
    else if (tipo === "perfil") applyProfile(event.data);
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
    reportTitle();
  });
  /** O botão de configurações da barra lateral (o rótulo fica num span; o botão leva também o atalho). */
  function isSettingsButton(button) {
    if (button.closest("[data-ia-sh-conta]")) return false; // o rodapé do app não é o botão nativo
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
  /* ---- A barra lateral e o compositor na forma do app (plano A32, 10/12) ----
     Nada do que o Svelte desenha é apagado: o que sai da vista é escondido (`hide`) e o que entra é
     inserido ao lado, e a próxima volta do observador o recoloca se a interface o refizer. */
  const SVG_NS = "http://www.w3.org/2000/svg";
  function svgNode(name, attributes) {
    const node = document.createElementNS(SVG_NS, name);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
    return node;
  }
  /** Um ícone de traço, como os do app (o llama.css dá o traço pelo atributo `data-ia-sh-icone`). */
  function iconSvg(...shapes) {
    const svg = svgNode("svg", { viewBox: "0 0 24 24", "aria-hidden": "true", "data-ia-sh-icone": "" });
    svg.append(...shapes);
    return svg;
  }
  /** Lua no claro (vai para o escuro) e sol no escuro, como o botão do app. */
  function themeIcon(dark) {
    return dark
      ? iconSvg(svgNode("circle", { cx: "12", cy: "12", r: "4" }),
        svgNode("path", { d: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" }))
      : iconSvg(svgNode("path", { d: "M20.9 13A9 9 0 0 1 11 3.1 9 9 0 1 0 20.9 13Z" }));
  }
  // os mesmos traços do ui/painel.html (#sidebar-settings e #i-new)
  const settingsIcon = () => iconSvg(svgNode("path", { d: "M4 7h3m4 0h9M4 17h9m4 0h3" }),
    svgNode("circle", { cx: "9", cy: "7", r: "2" }), svgNode("circle", { cx: "15", cy: "17", r: "2" }));
  const newIcon = () => iconSvg(svgNode("path", { d: "M12 4H7a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-5" }),
    svgNode("path", { d: "m17 3.5 3.5 3.5L12 15.5l-4.5 1 1-4.5z" }));
  const chevronIcon = () => iconSvg(svgNode("path", { d: "m8 10 4 4 4-4" }));
  const rectOf = element => {
    const r = element.getBoundingClientRect();
    return { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
  };
  const cleanText = (value, max) => typeof value === "string" ? value.trim().slice(0, max) : "";

  /* O que o app conta: o nome do modelo escolhido, o mapa id -> nome e o nome do usuário. */
  let modelName = "Modelo";
  let modelNames = new Map();
  let profileName = "Usuário";
  function applyModel(data) {
    const name = cleanText(data.nome, 200);
    if (name) modelName = name;
    const next = new Map();
    if (data.nomes && typeof data.nomes === "object" && !Array.isArray(data.nomes)) {
      for (const [id, label] of Object.entries(data.nomes).slice(0, 200)) {
        const shown = cleanText(label, 200);
        if (id.length <= 200 && shown) next.set(id, shown);
      }
    }
    modelNames = next;
    placeModelButton();
    scheduleRelabel(true);
  }
  function applyProfile(data) {
    const name = cleanText(data.nome, 80);
    profileName = name || "Usuário";
    placeFooter();
  }

  /* ---- O botão do modelo, na barra de ações do compositor (Q1) ----
     O seletor do Llama Chat (botão `inline-grid` sem rótulo, no `div` que antecede o Pular o
     raciocínio, o Parar e o Enviar) fica escondido pelo llama.css; o botão do app entra logo depois
     dele. Sem o seletor (o Llama Chat não o desenha), entra antes do Pular o raciocínio ou do Enviar. */
  function makeModelButton() {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("data-ia-sh-modelo", "");
    button.setAttribute("aria-haspopup", "menu");
    const label = document.createElement("span");
    label.setAttribute("data-ia-sh-modelo-nome", "");
    button.append(label, chevronIcon());
    button.addEventListener("click", () => tellApp({ tipo: "menu", qual: "modelo", rect: rectOf(button) }));
    return button;
  }
  function placeModelButton() {
    if (settingsOnly || window.parent === window) return;
    for (const surface of document.querySelectorAll(".chat-form-surface")) {
      const scope = surface.closest("form") || surface;
      let button = scope.querySelector("[data-ia-sh-modelo]");
      if (!button) button = makeModelButton();
      const native = scope.querySelector('button[class*="inline-grid"][class*="rounded-sm"]:not([aria-label])');
      if (native) {
        if (button.previousElementSibling !== native) native.after(button);
      } else {
        const before = scope.querySelector('button[title="Skip reasoning"], button[title="Pular o raciocínio"], button[type="submit"]');
        if (before && button.nextElementSibling !== before) before.before(button);
      }
      const name = button.querySelector("[data-ia-sh-modelo-nome]");
      if (name.textContent !== modelName) name.textContent = modelName;
      const label = "Escolher modelo: " + modelName;
      if (button.getAttribute("aria-label") !== label) { button.setAttribute("aria-label", label); button.title = modelName; }
    }
  }

  /* ---- O nome do modelo no selo de cada resposta (Q3) ----
     O selo mostra o id cru; o texto vira o nome do menu do app e o id vai para a dica. Os nós de
     texto são trocados no lugar (o Svelte só os reescreve quando o id muda), então vale também para
     as mensagens do histórico e quando o mapa chega depois do desenho. Nada guardado muda. */
  const relabeled = new Map(); // nó de texto -> { id, nome }
  let relabelTimer = null;
  let relabelAt = 0;
  function scheduleRelabel(now) {
    if (settingsOnly || relabelTimer !== null) return;
    const wait = now ? 0 : Math.max(0, relabelAt + 300 - Date.now());
    relabelTimer = setTimeout(() => { relabelTimer = null; relabelAt = Date.now(); relabelModels(); }, wait);
  }
  function relabelModels() {
    const root = document.querySelector("[data-ia-sh-conversa]");
    if (!root) return;
    for (const [node, info] of relabeled) {
      const name = modelNames.get(info.id);
      if (!node.isConnected || node.nodeValue !== info.nome) { relabeled.delete(node); continue; }
      if (name && name !== info.nome) { node.nodeValue = name; info.nome = name; }
    }
    if (!modelNames.size) return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.nodeValue;
      if (!text || text.length > 200) continue;
      const id = text.trim();
      const name = modelNames.get(id);
      if (!name || name === id) continue;
      const parent = node.parentElement;
      if (!parent || parent.closest('[class*="markdown"], [class*="prose"], pre, code, textarea, [contenteditable]')) continue;
      if ([...parent.childNodes].some(other => other !== node && other.nodeType === Node.TEXT_NODE && other.nodeValue.trim())) continue;
      node.nodeValue = name;
      relabeled.set(node, { id, nome: name });
      parent.title = id;
    }
  }

  /* ---- O título da conversa de agora, para o cabeçalho do app (Q4) ----
     A conversa é a do endereço (#/chat/<id>). O título vem do que o Llama Chat já escreve no topo da
     conversa (`.sidebar-reveal-pin-top > p`); sem ele, do banco da conversa (o mesmo da cópia). */
  const PLACEHOLDER_TITLES = ["Nova conversa", "New chat"];
  let lastTitle;
  let titleFromDbAt = 0;
  let titleFromDbId = null;
  let titleFromDb = null;
  const chatId = () => { const m = /^#\/chat\/([^/?#]+)/.exec(location.hash); return m ? decodeURIComponent(m[1]) : null; };
  function domTitle() {
    const p = document.querySelector(".sidebar-reveal-pin-top > p");
    if (p && p.textContent.trim()) return p.textContent.trim();
    // A página da conversa leva o nome no título da aba ("<nome> - Llama Chat") e o troca na hora,
    // também quando o modelo dá o título depois da primeira resposta; o banco ficava para trás.
    const named = /^(.*) - Llama Chat$/.exec(document.title);
    const name = named ? named[1].trim() : "";
    return name && name !== "Chat" ? name : "";
  }
  async function dbTitle(id) {
    let db = null;
    try {
      db = await openDb();
      if (!db) return "";
      const row = await request(db.transaction("conversations", "readonly").objectStore("conversations").get(id));
      return row && typeof row.name === "string" ? row.name.trim() : "";
    } catch { return ""; } finally { if (db) db.close(); }
  }
  async function reportTitle() {
    if (settingsOnly || window.parent === window) return;
    const id = chatId();
    let title = id ? domTitle() : "";
    if (id && !title) {
      if (titleFromDbId !== id || Date.now() - titleFromDbAt > 1500) {
        titleFromDbId = id; titleFromDbAt = Date.now();
        titleFromDb = await dbTitle(id);
      }
      if (chatId() === id) title = titleFromDb;
      else return;
    }
    const next = id && title && !PLACEHOLDER_TITLES.includes(title) ? title.slice(0, 200) : null;
    if (next === lastTitle) return;
    lastTitle = next;
    tellApp({ tipo: "titulo", texto: next });
  }
  /** A lista de conversas corta os nomes compridos: o nome inteiro vai na dica (Q6). */
  function titleSidebarItems() {
    for (const row of document.querySelectorAll('aside button.group[class~="min-h-9"]')) {
      const text = (row.querySelector(".truncate") || row).textContent.trim();
      const mine = row.getAttribute("data-ia-sh-dica");
      if (!text || (row.title && row.title !== mine)) continue;
      if (text !== mine) { row.title = text; row.setAttribute("data-ia-sh-dica", text); }
    }
  }

  /* ---- A barra lateral: a primeira linha e o rodapé do app (Q5) ---- */
  const rowLabel = button => (button.querySelector("span.truncate") || button).textContent.trim();
  function placeSidebarRows() {
    const aside = document.querySelector("aside");
    if (!aside) return;
    for (const button of aside.querySelectorAll("button")) {
      if (button.closest("[data-ia-sh-conta]") || button.matches('button.group[class~="min-h-9"]')) continue; // a conversa chamada "Nova conversa" não é a ação
      const label = rowLabel(button);
      if (label === "Buscar" || label === "Search") {
        hide(button.querySelector("kbd")); // o Ctrl+K deixou de ser o da busca
      } else if (label === "Nova conversa" || label === "New chat") {
        const native = button.querySelector("svg:not([data-ia-sh-icone])");
        if (native && !button.querySelector("[data-ia-sh-icone]")) {
          const icon = newIcon();
          icon.setAttribute("class", native.getAttribute("class") || "");
          native.before(icon);
        }
        if (native) hide(native);
        hide(button.querySelector("kbd:not([data-ia-sh-kbd])"));
        if (!button.querySelector("[data-ia-sh-kbd]")) {
          const hint = document.createElement("kbd");
          hint.setAttribute("data-ia-sh-kbd", "");
          hint.textContent = "Ctrl K";
          button.append(hint);
        }
      }
    }
  }
  /** O rodapé do app: a inicial e o nome (menu do usuário), as configurações e o tema. */
  function buildFooter() {
    const footer = document.createElement("div");
    footer.setAttribute("data-ia-sh-conta", "");
    footer.setAttribute("role", "group");
    footer.setAttribute("aria-label", "Perfil e preferências");
    const user = document.createElement("button");
    user.type = "button";
    user.setAttribute("data-ia-sh-usuario", "");
    user.setAttribute("aria-haspopup", "menu");
    user.title = "Menu do usuário";
    const avatar = document.createElement("span");
    avatar.setAttribute("data-ia-sh-avatar", "");
    avatar.setAttribute("aria-hidden", "true");
    const name = document.createElement("span");
    name.setAttribute("data-ia-sh-nome", "");
    user.append(avatar, name);
    user.addEventListener("click", () => tellApp({ tipo: "menu", qual: "usuario", rect: rectOf(user) }));
    const settings = document.createElement("button");
    settings.type = "button";
    settings.setAttribute("data-ia-sh-config", "");
    settings.setAttribute("aria-label", "Configurações");
    settings.title = "Configurações";
    settings.append(settingsIcon());
    settings.addEventListener("click", () => tellApp({ tipo: "configuracoes", pagina: "geral" }));
    const theme = document.createElement("button");
    theme.type = "button";
    theme.setAttribute("data-ia-sh-tema", "");
    theme.addEventListener("click", () => tellApp({ tipo: "tema-alternar" }));
    footer.append(user, settings, theme);
    return footer;
  }
  function placeFooter() {
    if (settingsOnly || window.parent === window) return;
    const aside = document.querySelector("aside");
    if (!aside) return;
    let footer = aside.querySelector("[data-ia-sh-conta]");
    const native = [...aside.querySelectorAll("button")].find(isSettingsButton);
    // o grupo nativo (a linha "Configurações" e o que mais morar com ela) sai da vista
    const group = native && native.parentElement ? native.parentElement.parentElement : null;
    if (group && group !== aside) {
      hide(group);
      if (!footer) footer = buildFooter();
      if (group.nextElementSibling !== footer) group.after(footer);
    }
    if (!footer) return;
    const initial = ([...profileName][0] || "").toLocaleUpperCase("pt-BR") || "U";
    const avatar = footer.querySelector("[data-ia-sh-avatar]");
    const name = footer.querySelector("[data-ia-sh-nome]");
    if (avatar.textContent !== initial) avatar.textContent = initial;
    if (name.textContent !== profileName) name.textContent = profileName;
    const button = footer.querySelector("[data-ia-sh-tema]");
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
  /* ---- As fotos do pedido de chat, como na interface própria do app (anexos.js) ----
     O Llama Chat manda a foto como foi anexada (um PNG de alguns MB) em toda volta da conversa, e
     o servidor mede o pedido em bytes: uma foto dessas virava "1,4 milhão de tokens" (10/12). Aqui
     ela segue com o lado maior até 1536 px, como na interface própria, em JPEG ou PNG (o que ficar
     menor). A conversa guarda a original; a redução de cada foto é lembrada, para não refazer a
     cada volta. */
  const PHOTO_EDGE = 1536;
  const PHOTO_QUALITY = 0.86;
  const PHOTO_KEEP = 512 * 1024; // um data URL pequeno e já no lado certo segue como está
  const reducedPhotos = new Map();
  async function reducePhoto(url) {
    if (reducedPhotos.has(url)) return reducedPhotos.get(url);
    let result = url;
    try {
      const img = new Image();
      img.src = url;
      await img.decode();
      const { naturalWidth: w, naturalHeight: h } = img;
      const scale = Math.min(1, PHOTO_EDGE / Math.max(w, h));
      if (w > 0 && h > 0 && (scale < 1 || url.length > PHOTO_KEEP)) {
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(w * scale));
        canvas.height = Math.max(1, Math.round(h * scale));
        const ctx = canvas.getContext("2d");
        ctx.fillStyle = "#fff"; // a transparência de um PNG vira branco, não preto
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        // foto vai melhor em JPEG; desenho de cores chapadas, em PNG: segue o menor dos três
        for (const candidate of [canvas.toDataURL("image/jpeg", PHOTO_QUALITY), canvas.toDataURL("image/png")]) {
          if (candidate.length < result.length) result = candidate;
        }
      }
    } catch { /* a foto segue como veio */ }
    if (reducedPhotos.size >= 64) reducedPhotos.clear();
    reducedPhotos.set(url, result);
    return result;
  }
  /** O corpo do pedido com as fotos reduzidas; sem foto (ou ilegível), o pedido segue igual. */
  async function withReducedPhotos(init) {
    const body = init && init.body;
    if (typeof body !== "string" || !body.includes("data:image/")) return init;
    let request;
    try { request = JSON.parse(body); } catch { return init; }
    const parts = [];
    for (const message of Array.isArray(request.messages) ? request.messages : []) {
      for (const part of Array.isArray(message && message.content) ? message.content : []) {
        const url = part && part.type === "image_url" && part.image_url && part.image_url.url;
        if (typeof url === "string" && url.startsWith("data:image/") && !url.startsWith("data:image/svg")) parts.push(part);
      }
    }
    if (!parts.length) return init;
    await Promise.all(parts.map(async part => { part.image_url.url = await reducePhoto(part.image_url.url); }));
    return { ...init, body: JSON.stringify(request) };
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
      // o degrau do "Tentar com" é lido agora, antes de reduzir as fotos (ele vale por poucos segundos)
      return withReducedPhotos(withRetryTier(input, init)).then(next => nativeFetch(input, next)).then(response => {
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
      // o botão de salvar sai da vista (a gravação é sozinha); some também a altura dele
      const save = saveButton();
      if (save && save.parentElement && !save.parentElement.hasAttribute("data-ia-sh-escondido")) save.parentElement.setAttribute("data-ia-sh-escondido", "");
      const buttons = sections();
      const names = buttons.map(b => b.textContent.trim());
      const current = buttons.findIndex(b => b.getAttribute("aria-current") === "page" || b.getAttribute("data-state") === "active" || b.getAttribute("aria-selected") === "true");
      const key = names.join("|") + "#" + current;
      if (names.length && key !== lastNames) { lastNames = key; tellApp({ tipo: "secoes", nomes: names, atual: Math.max(0, current) }); }
      const root = document.querySelector("[class*='settings-tabs-top']");
      const height = Math.ceil(root ? root.scrollHeight : document.documentElement.scrollHeight);
      if (Math.abs(height - lastHeight) > 1) { lastHeight = height; tellApp({ tipo: "altura", px: height }); }
    };
    // Cada mudança vale na hora, como no resto das configurações do app (10/12). O Llama Chat só
    // gravava no "Salvar os ajustes", que aparece no fim de um quadro comprido: fechar o balão sem
    // ele perdia a mudança (o "Pedir um título ao modelo" não pegava). O botão sai da vista e é
    // acionado aqui; ele valida os números e grava só o que mudou (o remendo em chat_ui.rs).
    const saveButton = () => [...document.querySelectorAll("button")]
      .find(b => ["Salvar os ajustes", "Save settings"].includes(b.textContent.trim()));
    let saveTimer = null;
    function saveNow() {
      clearTimeout(saveTimer);
      saveTimer = null;
      const button = saveButton();
      if (button) button.click();
    }
    const scheduleSave = () => { clearTimeout(saveTimer); saveTimer = setTimeout(saveNow, 250); };
    document.addEventListener("change", scheduleSave, true);
    // as caixas, as opções e os seletores do Llama Chat são botões: não disparam "change"
    document.addEventListener("click", event => {
      if (event.target.closest && event.target.closest('[role="radio"], [role="checkbox"], [role="switch"], [role="option"], [role="menuitemradio"]')) scheduleSave();
    }, true);
    window.addEventListener("message", event => {
      if (event.source !== window.parent || !event.data) return;
      // o balão fechou: o que foi digitado e ainda não saiu do campo também vale
      if (event.data.tipo === "salvar") {
        if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
        saveNow();
        return;
      }
      if (event.data.tipo !== "secao") return;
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
  /** A mensagem de sistema do Llama Chat (`systemMessage`, o id da caixa nos ajustes) ganha uma
   *  linha acima dela: o "Sobre você" do app entra antes dessa mensagem. */
  function pointToSystemMessage() {
    const field = document.getElementById("systemMessage");
    if (!field || field.previousElementSibling?.getAttribute("data-ia-sh-nota") === "personalizacao") return;
    const note = document.createElement("p");
    note.setAttribute("data-ia-sh-nota", "personalizacao");
    note.className = "text-caption text-muted-foreground"; // o mesmo das ajudas dos ajustes
    note.textContent = "O que você escreveu em Personalização (Sobre você) entra antes desta mensagem, "
      + "se “Usar no chat” estiver ligado.";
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
    pointToSystemMessage();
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
    requestAnimationFrame(() => { pending = false; hideSettingsButton(); reportEdge(); offerRetry(); placeFooter(); placeSidebarRows(); placeModelButton(); titleSidebarItems(); reportTitle(); scheduleRelabel(false); });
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
