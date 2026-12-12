"use strict";
/*
 * A pasta de trabalho do agente, no compositor: o botão à direita do seletor de modo (só no modo
 * agente) mostra onde o agente trabalha e abre um menu com os projetos, cada um com a pasta dele.
 * No início, escolher um projeto marca a próxima conversa (window.ProjectHome); numa conversa, move
 * a conversa para o projeto, e o agente passa a trabalhar na pasta dele na próxima mensagem.
 * "Novo projeto" escolhe uma pasta do computador e cria o projeto com o nome dela.
 * Sem projeto (ou num projeto sem pasta), vale a pasta padrão de Modelos e agentes.
 * À direita da pasta ficam as permissões do agente: Perguntar (o padrão), Aceitar edições,
 * Planejar e Controle total. A escolha fica nas configurações e vale para as próximas mensagens;
 * cada motor a traduz para o modo dele (decisão do dono, 04/12).
 * Carregado depois de projetos.js e conversas.js. Todo texto entra no DOM por textContent.
 */
(() => {
  const K = window.MemoryKit;
  const { h } = K;
  const chips = [...document.querySelectorAll("[data-workspace]")];
  const menu = document.querySelector("#workspace-menu");
  const options = menu.querySelector("#workspace-options");
  const search = menu.querySelector("#workspace-search");
  const folders = new Map();   // id do projeto -> pasta dele (null: usa a padrão)
  let query = "";

  const defaultFolder = () => document.querySelector("#agent-workdir").value.trim();
  const baseName = path => String(path).replace(/[\\/]+$/, "").split(/[\\/]/).pop() || String(path);
  const normalize = text => String(text).normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
  const projectOf = id => (id == null ? null : K.state.data.projects.find(p => p.id === id) || null);
  function activeConversation() {
    const info = routes[activeRoute];
    return info && info.conversationId ? window.Conversations.byId(info.conversationId) : null;
  }
  /** O projeto em que o agente trabalha: o da conversa aberta ou, no início, o marcado. */
  function currentProjectId() {
    if (activeRoute === "inicio") { const marked = window.ProjectHome.current(); return marked ? marked.id : null; }
    const conversation = activeConversation();
    return conversation && conversation.projectId != null ? conversation.projectId : null;
  }
  /** Onde o agente vai trabalhar com o projeto `id` (ou sem projeto). */
  const folderFor = id => (id != null && folders.get(id)) || defaultFolder();

  /* Para o envio do modo agente (painel.js): onde o agente trabalha agora e, quando não há
     pasta nenhuma, a pergunta. A pasta escolhida vira a padrão, como o botão de Modelos e agentes. */
  window.Workspace = {
    current: () => folderFor(currentProjectId()) || null,
    async ask() {
      const path = await Api.workdirPick("Onde o agente vai trabalhar?");
      if (!path) return null; // cancelou: a mensagem fica na caixa de texto
      document.querySelector("#agent-workdir").value = path;
      await saveSettings();
      document.dispatchEvent(new CustomEvent("ia:workspace"));
      return path;
    }
  };

  function render() {
    const project = projectOf(currentProjectId());
    const where = folderFor(project && project.id);
    const name = project ? project.name : where ? baseName(where) : "Escolher pasta";
    chips.forEach(chip => {
      chip.querySelector(".workspace-name").textContent = name;
      chip.title = where ? `O agente trabalha em ${where}` : "Escolha onde o agente trabalha";
      chip.setAttribute("aria-label", "Pasta de trabalho: " + name);
    });
    renderOptions(project ? project.id : null);
  }
  function option(label, hint, checked, onPick) {
    // o título mostra o caminho inteiro (a linha de baixo corta); o nome acessível começa pelo projeto
    const button = h("button", { type: "button", class: "composer-menu__option ws-option", role: "menuitemradio", "aria-checked": String(checked), tabindex: "-1",
      title: hint, "aria-label": `${label}, ${hint}` },
      h("span", { class: "ws-option__icon", "aria-hidden": "true" }, icon("#i-folder")),
      h("span", { class: "ws-option__text" }, label, h("small", { text: hint })),
      icon("#i-check"));
    button.addEventListener("click", onPick);
    return button;
  }
  function renderOptions(currentId) {
    const fallback = defaultFolder();
    const listed = K.state.data.projects.filter(p => !query || normalize(p.name + " " + (folders.get(p.id) || "")).includes(normalize(query)));
    const items = listed.map(p => option(p.name, folders.get(p.id) || (fallback ? "Pasta padrão: " + fallback : "Sem pasta ainda"), p.id === currentId, () => pick(p.id)));
    if (!query) items.push(option("Sem projeto", fallback ? "Pasta padrão: " + fallback : "Nenhuma pasta padrão", currentId === null, () => pick(null)));
    options.replaceChildren(h("div", { class: "composer-menu__heading", role: "presentation", text: "Projetos" }),
      ...(items.length ? items : [h("p", { class: "ws-empty", text: "Nenhum projeto com esse nome." })]));
  }

  /** Lê a pasta de cada projeto (o menu mostra onde cada um trabalha). */
  function loadFolders() {
    const projects = K.state.data.projects;
    return Promise.all(projects.map(p => Api.projectWorkdirGet(p.id).then(folder => [p.id, folder || null]).catch(() => [p.id, null])))
      .then(pairs => { folders.clear(); pairs.forEach(([id, folder]) => folders.set(id, folder)); render(); });
  }

  function close() { if (menu.matches(":popover-open")) menu.hidePopover(); }
  function focusChip() { const chip = chips.find(c => c.getClientRects().length); if (chip) chip.focus(); }
  function pick(projectId) {
    close();
    const project = projectOf(projectId);
    if (activeRoute === "inicio") { window.ProjectHome.set(project); focusChip(); return; }
    const conversation = activeConversation();
    if (!conversation) return;
    if ((conversation.projectId == null ? null : conversation.projectId) === projectId) { focusChip(); return; }
    if (activeRun && activeRun.conversationId === conversation.id) { toast("Espere a resposta terminar para trocar a pasta."); return; }
    window.Conversations.move(conversation, projectId).then(moved => {
      // o caminho fica no título do botão da pasta (render): o aviso só diz o que mudou
      toast(moved ? `Conversa movida para ${moved.name}.` : "Conversa tirada do projeto.");
      render(); focusChip();
    }).catch(failure);
  }
  // o seletor de pastas do Windows; o projeto nasce com o nome da pasta (projetos.js)
  menu.querySelector("[data-workspace-new]").addEventListener("click", () => {
    close();
    window.ProjectSettings.createFromFolder()
      .then(project => project && loadFolders().then(() => pick(project.id)))
      .catch(problem => failure(K.message(problem)));
  });
  menu.querySelector("[data-workspace-manage]").addEventListener("click", () => {
    close();
    const id = currentProjectId();
    window.ProjectSettings.open(id);
  });
  search.addEventListener("input", () => { query = search.value; render(); });
  search.addEventListener("keydown", event => {
    // as setas e o Esc ficam com o menu (painel.js); o resto é texto da busca
    if (!["ArrowDown", "ArrowUp", "Escape"].includes(event.key)) event.stopPropagation();
  });
  menu.addEventListener("toggle", () => {
    if (!menu.matches(":popover-open")) { if (query) { query = ""; search.value = ""; render(); } return; }
    loadFolders();
  });

  /* ---- Ligações ---- */
  ["ia:route", "ia:conversations", "ia:workspace"].forEach(name => document.addEventListener(name, render));
  document.addEventListener("ia:workspace", loadFolders);
  K.onChange(loadFolders);
  const workdir = document.querySelector("#agent-workdir");
  ["input", "change"].forEach(name => workdir.addEventListener(name, render));
  render();

  /* ---- Permissões do agente ---- */
  const modeMenu = document.querySelector("#permission-mode-menu");
  const modeChips = [...document.querySelectorAll("[data-permission-chip]")];
  const modeNames = { ask: "Perguntar", edits: "Aceitar edições", plan: "Planejar", full: "Controle total" };
  function renderMode() {
    const name = modeNames[agentPermissionMode] || modeNames.ask;
    modeChips.forEach(chip => {
      chip.querySelector(".permission-mode-name").textContent = name;
      chip.setAttribute("aria-label", "Permissões do agente: " + name);
      chip.dataset.mode = agentPermissionMode;
    });
    modeMenu.querySelectorAll("[data-permission-mode]").forEach(option => {
      option.setAttribute("aria-checked", String(option.dataset.permissionMode === agentPermissionMode));
    });
  }
  /** Grava o modo escolhido; se a gravação falhar, volta ao anterior. */
  function applyMode(chosen) {
    if (chosen === agentPermissionMode) return;
    const before = agentPermissionMode;
    agentPermissionMode = chosen;
    renderMode();
    saveSettings().then(saved => {
      if (!saved) { agentPermissionMode = before; renderMode(); return; }
      if (chosen === "full") toast("Controle total ligado.");
    });
  }
  /* O Controle total pede uma confirmação no próprio menu antes de gravar. Falha fechada: Esc, clique
     fora ou Cancelar fecham o menu e deixam o modo como estava; só "Ligar" grava. */
  const modeOptions = modeMenu.querySelector("#permission-mode-options");
  const modeConfirm = modeMenu.querySelector("#permission-confirm");
  function resetConfirm() { modeConfirm.hidden = true; modeOptions.hidden = false; }
  modeMenu.addEventListener("toggle", () => { if (!modeMenu.matches(":popover-open")) resetConfirm(); });
  modeMenu.querySelectorAll("[data-permission-mode]").forEach(option => option.addEventListener("click", () => {
    const chosen = option.dataset.permissionMode;
    if (chosen === "full" && agentPermissionMode !== "full") {
      modeOptions.hidden = true; modeConfirm.hidden = false;
      positionMenu(modeMenu, menuInvokers.get(modeMenu.id)); // a altura mudou
      modeConfirm.querySelector('[data-permission-confirm="cancel"]').focus();
      return;
    }
    closeComposerMenu("#permission-mode-menu");
    applyMode(chosen);
  }));
  modeConfirm.querySelectorAll("[data-permission-confirm]").forEach(button => button.addEventListener("click", () => {
    const on = button.dataset.permissionConfirm === "on";
    closeComposerMenu("#permission-mode-menu");
    if (on) applyMode("full");
  }));
  document.addEventListener("ia:permission-mode", renderMode);
  renderMode();
})();
