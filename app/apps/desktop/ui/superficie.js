"use strict";
/*
 * Chat | Agente (decisão do dono, 05/12): o seletor do cabeçalho troca de interface, como no
 * Claude Desktop. O chat é o Llama Chat (a interface do llama.cpp, servida pelo app em
 * 127.0.0.1) ou, em Configurações → Chat, a interface personalizada (a do próprio app); o agente é
 * sempre a do app. O modo de uma conversa nova vem daqui: o seletor de modo saiu do compositor.
 *
 * Sem a sensação de "um app dentro do outro" (decisão do dono, 05/12): o Llama Chat ocupa a janela
 * toda, o cabeçalho do app fica por cima dele no mesmo lugar dos dois lados (a página conta onde a
 * conversa dela começa), a troca anima somente o conteúdo e o cursor vai para a
 * caixa de texto. O tema, as cores e o português do Llama Chat vêm do servidor local (chat_ui.rs).
 *
 * Refino pedido pelo dono, 05/12: uma barra de controles fixa, na mesma ordem e posição, e um
 * estado de abertura compartilhado entre Chat e Agente. Trocar o modo só anima o conteúdo.
 */
(() => {
  const SURFACE_KEY = "ia.superficie";        // "chat" ou "agente": a última escolhida
  const INTERFACE_KEY = "ia.interfaceDoChat"; // "llama" (padrão) ou "custom"
  const SIDEBAR_KEY = "ia.sidebarExpanded";
  const surface = document.querySelector("#llama-surface");
  const frame = document.querySelector("#llama-frame");
  const interfaceSelect = document.querySelector("#chat-interface");
  const buttons = [...document.querySelectorAll("[data-surface-choice]")];
  const searchSwitch = document.querySelector("#chat-search");
  const sidebarToggle = document.querySelector("#sidebar-toggle");
  const narrow = matchMedia("(max-width: 760px)");
  const settingsFrame = document.querySelector("#chat-settings-frame");
  const settingsTabs = document.querySelector("#chat-tabs");
  const statusPill = document.querySelector("#llama-status");
  const statusPillText = document.querySelector("#llama-status-text");
  const searchNote = document.querySelector("#chat-search-note");
  const loadingText = document.querySelector("#llama-loading-text");
  const useCustom = document.querySelector("#llama-use-custom");
  const retryChat = document.querySelector("#llama-retry");
  /** Sem o aperto de mão nesse tempo, o iframe recarrega uma vez; depois, o dono escolhe. */
  const SLOW_MS = 10000;
  let chatUi = { url: null, reason: null };
  let llamaOrigin = null;
  let loaded = false;
  let llamaHash = "#/";
  let onLlama = false;
  let llamaModalOpen = false;
  let warned = false;
  let lastModel = null;
  const pageTitle = document.querySelector("#page-title");
  let llamaTitle = null; // o título que o Llama Chat contou (null: conversa nova)
  let ready = false; // o Llama Chat abriu e respondeu (pronto)
  let connected = false; // o aperto de mão já aconteceu, mesmo durante uma atualização de ajustes
  let drawn = false; // o Llama Chat avisou que desenhou a barra (pode vir antes do pronto)
  let settingsLoaded = false;
  let settingsChanged = false; // os ajustes do chat mudaram: o Llama Chat relê ao fechar o balão
  let settingsScroll = null;
  let attempts = 0; // recargas do iframe sem resposta
  let slowTimer = null;
  let gaveUp = false; // o dono escolheu a interface personalizada nesta sessão

  const stored = key => { try { return localStorage.getItem(key); } catch { return null; } };
  const store = (key, value) => { try { localStorage.setItem(key, value); } catch { /* segue sem lembrar */ } };
  let sidebarExpanded = stored(SIDEBAR_KEY) !== "false";
  let surfaceTimer;
  const chatInterface = () => stored(INTERFACE_KEY) === "custom" ? "custom" : "llama";
  const themeName = () => document.documentElement.dataset.theme === "dark" ? "escuro" : "claro";
  const themeMessage = () => ({ tipo: "tema", tema: themeName(), reduzirMovimento: !motionAllowed(),
    enviarComEnter: document.querySelector("#send-shortcut").value !== "ctrl-enter" });

  function tell(message) {
    if (loaded && llamaOrigin && frame.contentWindow) frame.contentWindow.postMessage(message, llamaOrigin);
  }
  /** "abrindo", "lento", "falhou" ou "pronto": até o pronto, o chat diz que está abrindo. */
  function setChatState(state, text) {
    surface.dataset.chatState = state;
    if (text) loadingText.textContent = text;
    useCustom.hidden = state !== "falhou";
    retryChat.hidden = state !== "falhou";
  }
  function frameUrl() {
    return chatUi.url + "/?tema=" + themeName() + "&barra=" + (sidebarExpanded ? "aberta" : "recolhida") +
      (attempts ? "&tentativa=" + attempts : "") + llamaHash;
  }
  /** O relógio só corre com a janela à vista: aberto na bandeja, o WebView pode adiar a carga. */
  function armSlowTimer() {
    clearTimeout(slowTimer);
    if (!loaded || connected || gaveUp || document.visibilityState !== "visible") return;
    slowTimer = setTimeout(onSlow, SLOW_MS);
  }
  document.addEventListener("visibilitychange", armSlowTimer);
  // O iframe não informa ao pai quando a conexão é recusada. Sem o aperto de mão, ele recarrega uma
  // vez e depois o chat oferece a interface personalizada; um pronto que chegue depois ainda vale
  // (até 10/12, a reserva era automática e valia até o app fechar).
  function onSlow() {
    if (connected || gaveUp) return;
    if (attempts < 1) {
      attempts++;
      drawn = false; // o iframe recarrega: o que ele desenhou antes não vale
      setChatState("lento", "O chat está demorando para abrir. Tentando de novo…");
      frame.src = frameUrl();
      armSlowTimer();
      return;
    }
    setChatState("falhou", "O Llama Chat não respondeu.");
  }
  /** O Llama Chat voltou (porta ocupada, início lento): recomeça a tentativa sem fechar o app. */
  retryChat.addEventListener("click", () => {
    if (gaveUp) return;
    attempts = 0;
    drawn = false;
    connected = false;
    setChatState("abrindo", "Abrindo o chat…");
    frame.src = frameUrl();
    armSlowTimer();
  });
  useCustom.addEventListener("click", () => {
    gaveUp = true;
    warned = true; // a tela já disse por quê
    chatUi = { url: null, reason: "O Llama Chat não respondeu." };
    document.querySelectorAll("[data-llama-setting]").forEach(row => { row.hidden = true; });
    goChat();
  });
  /** O Llama Chat desenhou: sai o "Abrindo o chat…". */
  function showDrawn() {
    if (gaveUp) return;
    clearTimeout(slowTimer);
    setChatState("pronto");
    focusLlama();
  }
  /** Carrega o Llama Chat uma vez; depois ele fica na página, mesmo escondido. */
  function load() {
    if (loaded || !chatUi.url) return;
    loaded = true;
    setChatState("abrindo", "Abrindo o chat…");
    frame.src = frameUrl();
    armSlowTimer();
  }
  /** O botão aceso: o Llama Chat é chat; na interface do app, vale o modo de agora. */
  function mark() {
    const current = onLlama || mode !== "Agente" ? "chat" : "agente";
    app.dataset.mode = current;
    buttons.forEach(button => button.setAttribute("aria-pressed", String(button.dataset.surfaceChoice === current)));
  }
  /** Uma única preferência: os controles nunca mudam de pai, ordem ou coordenada. */
  function renderSidebar() {
    app.dataset.sidebarExpanded = String(sidebarExpanded);
    // No Llama Chat a coluna está dentro do iframe; a coluna externa fica sem largura.
    app.classList.toggle("nav-collapsed", onLlama || !sidebarExpanded);
    app.classList.toggle("nav-open", !onLlama && sidebarExpanded && narrow.matches);
    document.querySelector("#sidebar").inert = onLlama || !sidebarExpanded;
    document.querySelector("#nav-scrim").hidden = onLlama || !sidebarExpanded || !narrow.matches;
    sidebarToggle.setAttribute("aria-expanded", String(sidebarExpanded));
    sidebarToggle.setAttribute("aria-controls", onLlama ? "llama-frame" : "sidebar");
    const label = (sidebarExpanded ? "Recolher" : "Abrir") + " barra lateral";
    sidebarToggle.setAttribute("aria-label", label);
    sidebarToggle.title = label;
    tell({ tipo: "barra-definir", aberta: sidebarExpanded });
  }
  function setSidebar(expanded) {
    sidebarExpanded = Boolean(expanded);
    store(SIDEBAR_KEY, String(sidebarExpanded));
    renderSidebar();
  }
  sidebarToggle.addEventListener("click", () => setSidebar(!sidebarExpanded));
  document.addEventListener("ia:sidebar-request", event => setSidebar(event.detail.expanded));
  narrow.addEventListener("change", renderSidebar);
  /** Sombra e bloqueio dos controles que ficam fora do iframe. */
  function renderModal() {
    const open = onLlama && llamaModalOpen;
    app.toggleAttribute("data-llama-modal", open);
    for (const node of document.querySelectorAll(".app-top, .sidebar-controls, #server-panel")) node.inert = open;
    if (open) closeComposerMenus();
  }
  /** O cabeçalho mostra o título da conversa do Llama Chat enquanto ele está na tela. */
  function applyLlamaTitle() {
    if (!pageTitle) return;
    if (onLlama) { pageTitle.textContent = llamaTitle || "Nova conversa"; return; }
    // de volta à interface do app: o título é o da tela dela (o início avisa projetos.js, que sabe
    // se a conversa nova nasce num projeto)
    pageTitle.textContent = (routes[activeRoute] && routes[activeRoute].title) || "Nova conversa";
    document.dispatchEvent(new CustomEvent("ia:titulo"));
  }
  /** Retângulo do iframe (coordenadas do iframe) para a janela do app; null se vier inválido. */
  function pageRect(rect) {
    if (!rect || typeof rect !== "object") return null;
    const { left, top, right, bottom } = rect;
    if (![left, top, right, bottom].every(n => Number.isFinite(n) && Math.abs(n) < 100000)) return null;
    const origin = frame.getBoundingClientRect();
    return { left: left + origin.left, top: top + origin.top, right: right + origin.left, bottom: bottom + origin.top };
  }
  /** O app diz ao Llama Chat o modelo escolhido (com o mapa id -> nome) e o nome do usuário. */
  function sendModel() {
    const names = {};
    if (typeof allModels !== "undefined") for (const model of allModels) if (model && model.id && model.name) names[model.id] = model.name;
    const picked = typeof selectedModel === "function" ? selectedModel() : null;
    const select = document.querySelector("#model-select");
    const name = (select && select.value) || (picked && picked.name) || "";
    if (name) tell({ tipo: "modelo", nome: String(name), nomes: names });
  }
  function sendProfile() {
    tell({ tipo: "perfil", nome: typeof currentNickname === "string" && currentNickname ? currentNickname : "Usuário" });
  }
  /** Põe o Llama Chat no lugar da conversa do app, ou o tira. */
  function setLlama(on) {
    if (on === onLlama && app.dataset.surface) return;
    onLlama = on;
    app.dataset.surface = on ? "llama" : "app";
    surface.hidden = !on;
    // um tema trocado enquanto o Llama Chat carregava pode não ter chegado: ao aparecer, ele recebe o de agora
    if (on) tell(themeMessage());
    mark();
    renderSidebar();
    renderModal();
    applyLlamaTitle();
  }

  /** Vai para o início já, no mesmo quadro da troca: pelo endereço (navigate), a troca de tela
   *  viria depois, com a transição dela por cima desta. */
  function goHome() {
    if (activeRoute === "inicio") return;
    history.pushState(null, "", "#inicio");
    show("inicio");
  }
  /** O cursor vai para a caixa de texto do Llama Chat (quando ele já respondeu). */
  function focusLlama() {
    if (!onLlama || !ready) return;
    frame.focus();
    tell({ tipo: "foco" });
  }
  function goChat() {
    setMode("Chat");
    store(SURFACE_KEY, "chat");
    if (chatInterface() === "llama" && chatUi.url) { load(); setLlama(true); focusLlama(); return; }
    if (chatInterface() === "llama" && chatUi.reason && !warned) {
      warned = true;
      toast(chatUi.reason + " O chat usa a interface personalizada.");
    }
    setLlama(false);
    // na conversa de um agente, o chat começa uma conversa nova
    if (routes[activeRoute] && ["agente", "servidor"].includes(routes[activeRoute].view)) goHome();
    mark();
  }
  function goAgent() {
    setLlama(false);
    setMode("Agente");
    store(SURFACE_KEY, "agente");
    // Sai da página completa do servidor e do chat para a interface do agente.
    const view = routes[activeRoute] && routes[activeRoute].view;
    if (view !== "agente") goHome();
    mark();
  }

  // A coluna e os controles ficam parados; só a lista e a conversa entram, com movimento curto.
  buttons.forEach(button => button.addEventListener("click", () => {
    const chat = button.dataset.surfaceChoice === "chat";
    cancelVisualTransition();
    if (location.hash.slice(1) !== activeRoute) history.replaceState(null, "", "#" + activeRoute);
    const wantsLlama = chat && chatInterface() === "llama" && Boolean(chatUi.url);
    if (routes[activeRoute]?.view !== "servidor" && (chat ? (wantsLlama ? onLlama : !onLlama && mode !== "Agente") : !onLlama && mode === "Agente")) return;
    clearTimeout(surfaceTimer);
    delete app.dataset.surfaceEnter;
    app.classList.add("surface-changing");
    closeComposerMenus();
    if (chat) goChat(); else goAgent();
    // Consolida a geometria sem animar a coluna externa que troca pela coluna do iframe.
    app.getBoundingClientRect();
    if (motionAllowed()) {
      app.dataset.surfaceEnter = chat ? "chat" : "agente";
      if (onLlama) tell({ tipo: "apresentar" });
    }
    surfaceTimer = setTimeout(() => { delete app.dataset.surfaceEnter; app.classList.remove("surface-changing"); }, 220);
  }));
  // Trocar de tela pela interface do app (a página do servidor, uma conversa do app) tira o Llama
  // Chat; voltar ao início no modo Chat o traz de volta: o Voltar, a bandeja e apagar uma conversa
  // não deixam mais a interface personalizada com o Chat aceso (10/12).
  document.addEventListener("ia:route", () => {
    const view = routes[activeRoute] && routes[activeRoute].view;
    const chatHome = view === "inicio" && mode !== "Agente" && chatInterface() === "llama" && Boolean(chatUi.url);
    if (chatHome && !onLlama) { load(); setLlama(true); focusLlama(); }
    else if (!chatHome && onLlama) setLlama(false);
    mark();
    applyLlamaTitle();
  });
  document.addEventListener("ia:mode", mark); // setMode (painel.js) avisa a troca de modo

  // "Novo" (e o Ctrl+K do app) com o Llama Chat na tela começa uma conversa nele
  document.addEventListener("click", event => {
    if (!onLlama || !(event.target.closest && event.target.closest("[data-new]"))) return;
    event.preventDefault(); event.stopPropagation();
    tell({ tipo: "nova" });
  }, true);

  // o que o Llama Chat conta: que abriu, onde está e onde a conversa dele começa
  window.addEventListener("message", event => {
    if (!llamaOrigin || event.origin !== llamaOrigin || event.source !== frame.contentWindow) return;
    const data = event.data || {};
    if (data.fonte !== "llama-chat") return;
    if (data.tipo === "modal" && typeof data.aberto === "boolean") {
      llamaModalOpen = data.aberto;
      renderModal();
    }
    if ((data.tipo === "rota" || data.tipo === "pronto") && typeof data.hash === "string" && data.hash.length < 200) llamaHash = data.hash;
    if (data.tipo === "estado") showLlamaStatus(data);
    if (data.tipo === "desenhado") {
      // sem o pronto não há aperto de mão: o relógio de espera segue valendo
      drawn = true;
      if (connected) showDrawn();
    }
    if (data.tipo === "pronto") {
      connected = true;
      ready = true;
      clearTimeout(slowTimer);
      // um llama.js sem o "desenhado" (ou uma página que não chegou a desenhar a barra) não prende
      // o "Abrindo o chat…" para sempre
      if (surface.dataset.chatState !== "pronto") {
        if (drawn) showDrawn();
        else setTimeout(showDrawn, 3000);
      }
      showLlamaStatus({}); // recarregado: nenhum pedido dele está em andamento
      // abriu (ou recarregou): o tema é o de agora, não o do endereço com que abriu
      tell(themeMessage());
      sendModel();
      sendProfile();
      tell({ tipo: "barra-definir", aberta: sidebarExpanded });
      searchSwitch.checked = Boolean(data.pesquisa);
      searchSwitch.disabled = false;
      focusLlama();
    }
    // A navegação e o tamanho do iframe não trocam a preferência de abertura escolhida no app.
    if (data.tipo === "barra" && typeof data.aberta === "boolean" && data.aberta !== sidebarExpanded) {
      tell({ tipo: "barra-definir", aberta: sidebarExpanded });
    }
    // os ajustes do chat mudaram (no balão das configurações): ele relê quando o balão fechar; a
    // gravação que o fechamento pede chega com o balão já fechado, e aí ele relê na hora
    if (data.tipo === "ajustes-mudaram") {
      if (dialog.open) settingsChanged = true;
      else tell({ tipo: "recarregar" });
    }
    // o botão de configurações da barra do Llama Chat (e o atalho dele) abre o balão do app, no Chat
    if (data.tipo === "configuracoes") openSettings(data.pagina === "geral" ? "geral" : "chat");
    // o título da conversa dele, para o cabeçalho
    if (data.tipo === "titulo" && (data.texto === null || (typeof data.texto === "string" && data.texto.length <= 300))) {
      llamaTitle = data.texto && data.texto.trim() ? data.texto.trim() : null;
      applyLlamaTitle();
    }
    // o modelo e o menu do usuário abrem no app, ancorados no botão que o Llama Chat desenhou
    if (data.tipo === "menu" && (data.qual === "modelo" || data.qual === "usuario") && typeof openMenuAt === "function") {
      const rect = pageRect(data.rect);
      if (rect) openMenuAt(data.qual === "modelo" ? "model-menu" : "user-menu", rect, frame);
    }
    if (data.tipo === "aviso" && typeof data.texto === "string") toast(data.texto);
    // o botão de tema da barra do Llama Chat: o mesmo do rodapé do app, que grava a preferência
    if (data.tipo === "tema-alternar") document.querySelector("#ahri-theme").click();
  });
  // os ajustes do chat, dentro do balão: as partes viram abas, e o quadro tem a altura do conteúdo
  window.addEventListener("message", event => {
    if (!llamaOrigin || event.origin !== llamaOrigin || event.source !== settingsFrame.contentWindow) return;
    const data = event.data || {};
    if (data.fonte !== "llama-chat") return;
    if (data.tipo === "pronto") settingsFrame.contentWindow.postMessage(themeMessage(), llamaOrigin);
    if (data.tipo === "secoes" && Array.isArray(data.nomes)) renderSettingsTabs(data.nomes.slice(0, 20), data.atual);
    if (data.tipo === "altura" && Number.isFinite(data.px)) {
      settingsFrame.style.height = Math.max(120, Math.min(data.px, 20000)) + "px";
      if (settingsScroll !== null) document.querySelector("#settings-content").scrollTop = settingsScroll;
    }
  });
  function renderSettingsTabs(names, current) {
    const existing = [...settingsTabs.children];
    if (existing.length === names.length && existing.every((button, i) => button.textContent === String(names[i]))) {
      existing.forEach((button, i) => button.setAttribute("aria-pressed", String(i === current)));
      return; // mantém o foco na aba acionada pelo teclado
    }
    settingsTabs.replaceChildren(...names.map((name, index) => {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "pg-chip mem-tab";
      chip.textContent = String(name);
      chip.setAttribute("aria-pressed", String(index === current));
      chip.addEventListener("click", () => {
        settingsScroll = document.querySelector("#settings-content").scrollTop;
        setTimeout(() => { settingsScroll = null; }, 500);
        settingsTabs.querySelectorAll(".mem-tab").forEach(other => other.setAttribute("aria-pressed", String(other === chip)));
        settingsFrame.contentWindow.postMessage({ tipo: "secao", indice: index }, llamaOrigin);
      });
      return chip;
    }));
  }
  /** O quadro dos ajustes carrega na primeira vez que o painel Chat aparece. */
  function loadSettings() {
    if (settingsLoaded || !chatUi.url) return;
    settingsLoaded = true;
    settingsFrame.src = chatUi.url + "/?ajustes=1&tema=" + themeName() + "#/settings";
  }
  new MutationObserver(() => { if (!document.querySelector("#settings-chat").hidden) loadSettings(); })
    .observe(document.querySelector("#settings-chat"), { attributes: true, attributeFilter: ["hidden"] });
  // fechar o balão com os ajustes do chat mudados: o Llama Chat da conversa relê a configuração
  dialog.addEventListener("close", () => {
    // a mudança que ainda não saiu do campo (um texto sendo digitado) é gravada agora
    if (settingsLoaded && llamaOrigin && settingsFrame.contentWindow) settingsFrame.contentWindow.postMessage({ tipo: "salvar" }, llamaOrigin);
    if (!settingsChanged) return;
    settingsChanged = false;
    tell({ tipo: "recarregar" });
  });
  // o tema do app vale para o Llama Chat (e para os ajustes dele no balão)
  // O atalho de envio também é único: a preferência salva vale nos dois compositores.
  document.addEventListener("ia:settings", () => {
    tell(themeMessage());
    sendProfile();
    sendModel();
    if (settingsLoaded && llamaOrigin) settingsFrame.contentWindow.postMessage(themeMessage(), llamaOrigin);
  });
  new MutationObserver(() => {
    tell(themeMessage());
    if (settingsLoaded && llamaOrigin && settingsFrame.contentWindow) settingsFrame.contentWindow.postMessage(themeMessage(), llamaOrigin);
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  new MutationObserver(() => {
    tell(themeMessage());
    if (settingsLoaded && llamaOrigin) settingsFrame.contentWindow.postMessage(themeMessage(), llamaOrigin);
  }).observe(app, { attributes: true, attributeFilter: ["data-reduce-motion"] });
  matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", () => {
    tell(themeMessage());
    if (settingsLoaded && llamaOrigin) settingsFrame.contentWindow.postMessage(themeMessage(), llamaOrigin);
  });
  // outro modelo de chat: o Llama Chat relê o modelo (o pedido já usa o novo de qualquer jeito)
  document.addEventListener("ia:model", () => {
    sendModel();
    const picked = mode !== "Agente" && typeof selectedModel === "function" ? selectedModel() : null;
    if (!picked || picked.id === lastModel) return;
    const first = lastModel === null;
    lastModel = picked.id;
    if (!first) setTimeout(() => tell({ tipo: "recarregar", modelo: true }), 800);
  });

  /* ---- A linha de estado do pedido do Llama Chat, no cabeçalho (decisão do dono, 04/12) ----
     A página pergunta ao servidor local enquanto um pedido dela está em andamento e conta aqui.
     O texto é o mesmo da linha do chat do app (statusText, ligacao.js). */
  function showLlamaStatus(data) {
    const queued = Number.isInteger(data.fila) && data.fila > 0 ? "Na fila: posição " + data.fila : null;
    const line = data.linha && typeof data.linha === "object" ? statusText(data.linha) : null;
    // o servidor sobe o degrau de contexto para este pedido: o mesmo aviso do chat do app
    const growing = typeof data.contexto === "string" && /^\d+k$/.test(data.contexto)
      ? "Ampliando o contexto para " + tierDisplay(data.contexto) + "…" : null;
    const text = data.ativo ? queued || growing || line : null;
    statusPill.hidden = !text;
    statusPillText.textContent = text || "";
  }

  /* ---- Configurações → Chat: a interface e a pesquisa na web ---- */
  /** O modelo do chat (o do Llama Chat): no chat, o escolhido agora; no agente, o gravado. */
  function chatModel() {
    const picked = mode !== "Agente" ? selectedModel() : null;
    if (picked) return picked;
    const id = savedSettings && savedSettings.model;
    return allModels.find(model => model.id === id) || null;
  }
  /** A pesquisa na web só vale com um modelo que usa ferramentas: o interruptor diz quando não. */
  function updateSearchNote() {
    const model = chatModel();
    const off = Boolean(model) && !model.tools;
    searchNote.hidden = !off;
    if (!off) { searchNote.textContent = ""; return; }
    const usable = allModels.filter(other => other.tools && other.role !== "agent").map(other => other.name);
    searchNote.textContent = "Indisponível com o " + model.name + ": ele não usa ferramentas." +
      (usable.length ? " Funciona com: " + usable.join(", ") + "." : "");
  }
  document.addEventListener("ia:model", updateSearchNote);
  new MutationObserver(() => { if (!document.querySelector("#settings-chat").hidden) updateSearchNote(); })
    .observe(document.querySelector("#settings-chat"), { attributes: true, attributeFilter: ["hidden"] });

  // a pesquisa na web é do Llama Chat: com a interface personalizada a linha some
  const searchRow = searchSwitch.closest("label");
  const syncSearchRow = () => { searchRow.hidden = !chatUi.url || chatInterface() !== "llama"; };
  interfaceSelect.value = chatInterface();
  interfaceSelect.addEventListener("change", () => {
    store(INTERFACE_KEY, interfaceSelect.value === "custom" ? "custom" : "llama");
    syncSearchRow();
    if (onLlama || mode !== "Agente") goChat(); // o chat está na tela: troca já
  });
  // a pesquisa mora na configuração do Llama Chat: ele grava e recarrega, e o pronto confirma
  searchSwitch.addEventListener("change", () => {
    if (!ready) return;
    searchSwitch.disabled = true;
    ready = false;
    tell({ tipo: "pesquisa", ligada: searchSwitch.checked });
  });

  /* ---- Abertura: a última interface escolhida (o chat na primeira vez) ---- */
  renderSidebar();
  // Quando é o Llama Chat que vai abrir, o "Abrindo o chat…" aparece já, sem a interface do app por
  // baixo enquanto o endereço dele não chega.
  if (stored(SURFACE_KEY) !== "agente" && chatInterface() === "llama" && !location.hash.startsWith("#c-")) {
    setChatState("abrindo", "Abrindo o chat…");
    setLlama(true);
  }
  Api.chatUi().then(info => {
    if (info) chatUi = info;
    try { llamaOrigin = chatUi.url ? new URL(chatUi.url).origin : null; } catch { llamaOrigin = null; }
  }).catch(() => {}).finally(() => {
    // sem o Llama Chat, as opções dele não aparecem
    document.querySelectorAll("[data-llama-setting]").forEach(row => { row.hidden = !chatUi.url; });
    syncSearchRow();
    // carregado escondido, o Llama Chat abre na hora quando o seletor trocar para o chat
    if (chatUi.url && chatInterface() === "llama") setTimeout(load, 1200);
    // aberto no endereço de uma conversa do app (a janela recarregou): fica nela
    if (location.hash.startsWith("#c-")) { setLlama(false); mark(); renderSidebar(); return; }
    if (stored(SURFACE_KEY) === "agente") goAgent(); else goChat();
    renderSidebar();
  });
})();
