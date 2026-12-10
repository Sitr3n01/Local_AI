"use strict";
/*
 * Projetos, nas configurações (Projetos): a lista dos projetos e, ao abrir um, a página
 * dele, com "Sobre o projeto" (nome e descrição, o que um agente lê), a pasta de trabalho, as
 * conversas, as memórias e a exclusão. Um projeto nasce de uma pasta do computador: "Novo projeto"
 * abre o seletor de pastas do Windows, e o projeto leva o nome da pasta (decisão do dono, 04/12). A barra lateral (conversas.js) lista as conversas de cada
 * projeto; o botão da pasta no compositor (pasta.js) escolhe o projeto do agente.
 * "Nova conversa" num projeto abre o início com o projeto marcado (window.ProjectHome): a conversa
 * nasce nele. O projeto não entra no prompt; um agente só lê a memória com a permissão do dono.
 * Os dados vêm do MemoryKit (memoria.js). Todo texto entra no DOM por textContent.
 */
(() => {
  const K = window.MemoryKit;
  const { h, state } = K;
  const panel = document.querySelector("#settings-projetos");
  const index = panel.querySelector("#prj-index");
  const detail = panel.querySelector("#prj-detail");
  let selectedId = null;   // projeto aberto na página; null mostra a lista
  let query = "";
  let deleting = false;

  const current = () => state.data.projects.find(p => p.id === selectedId) || null;
  const notesOf = id => state.data.memories.filter(note => note.projectId === id);
  const countText = n => n === 1 ? "1 memória" : `${n} memórias`;
  const panelOpen = () => dialog.open && !panel.hidden;

  /** Mostra a lista (`id` nulo) ou a página de um projeto. */
  function select(id) {
    selectedId = id;
    if (id !== null && !current()) selectedId = null;
    index.hidden = selectedId !== null;
    detail.hidden = selectedId === null;
    document.querySelector("#settings-content").scrollTop = 0;
    if (selectedId === null) renderIndex();
    else { const project = current(); renderDetail(); loadConversations(project); }
  }
  /** Abre as configurações na página do projeto `id` (ou na lista). */
  function open(id = null) {
    if (dialog.open) showSettings("projetos"); else openSettings("projetos");
    select(id);
    (selectedId === null ? index.querySelector("#prj-search") : detail.querySelector("#prj-back")).focus();
  }
  const baseName = path => String(path).replace(/[\\/]+$/, "").split(/[\\/]/).pop() || String(path);
  /**
   * Escolhe uma pasta no seletor do Windows e cria o projeto dela, com o nome da pasta. Uma pasta
   * que já é de um projeto devolve esse projeto. Cancelar devolve `null`.
   */
  async function createFromFolder() {
    const folder = await Api.workdirPick("Pasta do novo projeto");
    if (!folder) return null;
    const projects = state.data.projects;
    const folders = await Promise.all(projects.map(p => Api.projectWorkdirGet(p.id).catch(() => null)));
    const known = projects.find((p, i) => folders[i] === folder);
    if (known) { toast(`Essa pasta já é do projeto ${known.name}.`); return known; }
    const saved = await Api.projectSave({ id: null, name: baseName(folder), summary: "" });
    await Api.projectWorkdirSet(saved.id, folder);
    await K.reload("projects");
    document.dispatchEvent(new CustomEvent("ia:workspace"));
    toast(`Projeto ${saved.name} criado com a pasta ${folder}.`);
    return state.data.projects.find(p => p.id === saved.id) || saved;
  }
  window.ProjectSettings = { open, createFromFolder };
  // "Projetos" na navegação das configurações volta sempre para a lista
  document.querySelector('[data-settings-tab="projetos"]').addEventListener("click", () => select(null));
  detail.querySelector("#prj-back").addEventListener("click", () => { select(null); index.querySelector("#prj-search").focus(); });

  /* ---- A lista ---- */
  const grid = index.querySelector("#prj-grid");
  const gridState = index.querySelector("#prj-state");
  function renderIndex() {
    grid.replaceChildren();
    grid.hidden = true;
    if (!state.loaded.projects) { K.setState(gridState, "Carregando…"); return; }
    if (state.errors.projects) { K.setState(gridState, state.errors.projects, () => K.reload("projects")); return; }
    const normalize = text => String(text).normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
    const items = state.data.projects.filter(p => !query || normalize(p.name + " " + p.summary).includes(normalize(query)));
    if (!items.length) {
      K.setState(gridState, state.data.projects.length ? "Nenhum projeto encontrado para essa busca."
        : "Nenhum projeto ainda. \"Novo projeto\" escolhe uma pasta do computador: o agente das conversas do projeto trabalha nela.");
      return;
    }
    K.setState(gridState, "");
    grid.hidden = false;
    items.forEach(p => {
      const button = h("button", { type: "button", class: "prj-item" },
        h("span", { class: "prj-item__icon", "aria-hidden": "true" }, icon("#i-folder")),
        h("span", { class: "prj-item__text" },
          h("strong", { class: "prj-item__name", text: p.name }),
          h("small", { text: p.summary || "Sem descrição ainda." }),
          h("small", { class: "prj-item__meta", text: `${countText(notesOf(p.id).length)} · alterado ${K.whenText(p.updatedAt)}` })),
        icon("#i-chevron", "prj-item__chevron"));
      button.addEventListener("click", () => { select(p.id); detail.querySelector("#prj-back").focus(); });
      grid.append(h("li", null, button));
    });
  }
  const newButton = index.querySelector("#prj-new");
  newButton.addEventListener("click", () => {
    newButton.disabled = true;
    createFromFolder()
      .then(project => { if (project) { select(project.id); detail.querySelector("#prj-about-summary").focus(); } })
      .catch(problem => failure(K.message(problem)))
      .finally(() => { newButton.disabled = false; });
  });
  index.querySelector("#prj-search").addEventListener("input", event => { query = event.target.value; renderIndex(); });

  /* ---- A página de um projeto ---- */
  const notesList = detail.querySelector("#prj-notes");
  const notesState = detail.querySelector("#prj-notes-state");
  const composer = K.createComposer(detail.querySelector("#prj-composer-slot"), { fixedProject: () => selectedId });
  const aboutForm = detail.querySelector("#prj-about");
  const aboutName = aboutForm.querySelector("#prj-about-name");
  const aboutSummary = aboutForm.querySelector("#prj-about-summary");
  const aboutSave = aboutForm.querySelector("#prj-about-save");
  const aboutStatus = aboutForm.querySelector("#prj-about-status");
  const aboutError = aboutForm.querySelector("#prj-about-error");
  const aboutCount = aboutForm.querySelector("#prj-about-count");
  const dangerActions = detail.querySelector("#prj-danger-actions");
  const deleteButton = detail.querySelector("#prj-delete");
  let shownId = null;   // projeto cujos campos estão no formulário
  let aboutDirty = false;

  function renderNotes(project) {
    notesList.replaceChildren();
    const notes = notesOf(project.id);
    if (!notes.length) { K.setState(notesState, "Nenhuma memória neste projeto ainda. Guarde as decisões e o que você quer que um agente saiba sobre ele."); return; }
    K.setState(notesState, "");
    notes.forEach(note => notesList.append(K.noteCard(note, { onEdit: composer.open, showProject: false, rerender: renderDetail })));
  }
  function updateCount() { aboutCount.textContent = `${[...aboutSummary.value].length} / 1000`; }
  function renderDetail() {
    const project = current();
    if (!project) return;
    detail.querySelector("#prj-name").textContent = project.name;
    detail.querySelector("#prj-meta").textContent = `${countText(notesOf(project.id).length)} · alterado ${K.whenText(project.updatedAt)}`;
    if (shownId !== project.id || !aboutDirty) {
      if (shownId !== project.id) { composer.close(); deleting = false; aboutStatus.textContent = ""; }
      shownId = project.id; aboutDirty = false;
      aboutName.value = project.name; aboutSummary.value = project.summary || "";
      aboutSave.disabled = true; aboutError.hidden = true;
      updateCount();
    }
    renderNotes(project);
    renderDanger(project);
    if (folderFor !== project.id) loadFolder(project);
  }
  aboutForm.addEventListener("input", () => { aboutDirty = true; aboutSave.disabled = false; aboutStatus.textContent = ""; updateCount(); });
  aboutForm.addEventListener("submit", event => {
    event.preventDefault();
    const project = current();
    if (!project) return;
    const name = aboutName.value.trim();
    if (!name) { aboutError.hidden = false; aboutError.textContent = "O projeto precisa de um nome."; aboutName.focus(); return; }
    aboutSave.disabled = true; aboutError.hidden = true;
    Api.projectSave({ id: project.id, name, summary: aboutSummary.value }).then(() => {
      aboutDirty = false; aboutStatus.textContent = "Salvo.";
      return K.reload("projects");
    }).catch(problem => { aboutSave.disabled = false; aboutError.hidden = false; aboutError.textContent = K.message(problem); });
  });

  function renderDanger(project) {
    if (!deleting) { dangerActions.replaceChildren(deleteButton); return; }
    const cancel = h("button", { type: "button", class: "pg-btn", text: "Cancelar" });
    const confirm = h("button", { type: "button", class: "pg-btn pg-btn--filled", text: "Apagar" });
    dangerActions.replaceChildren(h("span", { class: "mem-confirm__text", text: `Apagar "${project.name}"? Não dá para desfazer.` }), cancel, confirm);
    cancel.addEventListener("click", () => { deleting = false; renderDanger(project); deleteButton.focus(); });
    confirm.addEventListener("click", () => {
      confirm.disabled = true;
      Api.projectDelete(project.id).then(() => {
        deleting = false; toast("Projeto apagado.");
        if (homeProject && homeProject.id === project.id) setHome(null);
        select(null);
        if (window.refreshConversations) refreshConversations();
        return K.reload("projects", "memories");
      }).catch(problem => { confirm.disabled = false; failure(K.message(problem)); });
    });
    cancel.focus();
  }
  deleteButton.addEventListener("click", () => { deleting = true; const project = current(); if (project) renderDanger(project); });
  detail.querySelector("#prj-note-new").addEventListener("click", () => composer.open(null));

  /* ---- Pasta de trabalho do projeto (onde o agente das conversas dele trabalha) ---- */
  const folderPath = detail.querySelector("#prj-folder-path");
  const folderError = detail.querySelector("#prj-folder-error");
  const folderStatus = detail.querySelector("#prj-folder-status");
  const folderClear = detail.querySelector("#prj-folder-clear");
  const folderPick = detail.querySelector("#prj-folder-pick");
  let folderFor = null;   // projeto cuja pasta está na tela
  let folderToken = 0;    // só a resposta mais recente desenha
  function showFolder(folder) {
    folderPath.textContent = folder || "A pasta padrão";
    folderPath.classList.toggle("prj-folder__path--default", !folder);
    folderClear.hidden = !folder;
  }
  function loadFolder(project) {
    const token = ++folderToken;
    folderFor = project.id; folderError.hidden = true; folderStatus.textContent = "";
    Api.projectWorkdirGet(project.id)
      .then(folder => { if (token === folderToken) showFolder(folder); })
      .catch(problem => { if (token === folderToken) { showFolder(null); folderError.hidden = false; folderError.textContent = K.message(problem); } });
  }
  function saveFolder(folder) {
    const project = current();
    if (!project) return;
    const token = ++folderToken;
    folderPick.disabled = folderClear.disabled = true; folderError.hidden = true; folderStatus.textContent = "";
    Api.projectWorkdirSet(project.id, folder)
      .then(saved => {
        if (token === folderToken) { showFolder(saved); folderStatus.textContent = "Salvo."; }
        document.dispatchEvent(new CustomEvent("ia:workspace"));
      })
      .catch(problem => { if (token === folderToken) { folderError.hidden = false; folderError.textContent = K.message(problem); } })
      .finally(() => { folderPick.disabled = folderClear.disabled = false; });
  }
  folderPick.addEventListener("click", () => {
    Api.workdirPick("Pasta de trabalho do projeto").then(path => { if (path) saveFolder(path); }).catch(problem => failure(K.message(problem)));
  });
  folderClear.addEventListener("click", () => saveFolder(null));

  /* ---- Conversas do projeto ---- */
  const convList = detail.querySelector("#prj-convs");
  const convState = detail.querySelector("#prj-convs-state");
  let convFor = null;   // projeto cuja lista está na tela
  let convToken = 0;    // só a resposta mais recente desenha
  function loadConversations(project) {
    if (!project) return;
    const token = ++convToken;
    if (convFor !== project.id) { convList.replaceChildren(); K.setState(convState, "Carregando…"); }
    convFor = project.id;
    Api.conversationList(100, project.id).then(list => {
      if (token === convToken) renderConversations(list);
    }).catch(problem => {
      if (token === convToken) K.setState(convState, K.message(problem), () => loadConversations(project));
    });
  }
  function renderConversations(list) {
    convList.replaceChildren();
    if (!list.length) {
      K.setState(convState, "Nenhuma conversa neste projeto ainda. No modo agente, escolha o projeto no botão da pasta sob a caixa de texto, use Nova conversa aqui ou mova uma conversa pelo menu dela.");
      return;
    }
    K.setState(convState, "");
    list.forEach(c => {
      const link = h("a", { class: "prj-conv", href: "#c-" + c.id },
        h("span", { class: "prj-conv__title", text: c.title }),
        h("time", { class: "prj-conv__when", datetime: new Date(c.updatedAt).toISOString(), title: "Última mensagem em " + K.formatTime(c.updatedAt), text: K.whenText(c.updatedAt) }));
      link.addEventListener("click", () => dialog.close()); // a conversa abre atrás das configurações
      convList.append(h("li", null, link));
    });
  }
  // as conversas mudaram (envio terminou, conversa movida, renomeada ou apagada)
  document.addEventListener("ia:conversations", () => { if (panelOpen() && current()) loadConversations(current()); });

  /* ---- Nova conversa num projeto: o início abre com o projeto marcado, e a conversa nasce nele ---- */
  let homeProject = null;
  function markHome() {
    if (activeRoute !== "inicio") return;
    document.querySelector("#page-title").textContent = homeProject ? `Nova conversa em ${homeProject.name}` : routes.inicio.title;
  }
  // o Llama Chat saiu da tela: o título do início volta a dizer em que projeto a conversa nasce
  document.addEventListener("ia:titulo", markHome);
  function setHome(project) {
    homeProject = project ? { id: project.id, name: project.name } : null;
    markHome();
    document.dispatchEvent(new CustomEvent("ia:workspace"));
  }
  window.ProjectHome = {
    current: () => homeProject,
    /** Marca o projeto da próxima conversa do início (`null` tira a marca). */
    set: setHome,
    /** Abre o início limpo, com a próxima conversa nascendo em `project`. */
    start(project) {
      document.querySelector("[data-new]").click();   // limpa o início, volta ao Chat e leva para lá
      setHome(project);
    }
  };
  detail.querySelector("#prj-chat-new").addEventListener("click", () => {
    const project = current();
    if (!project) return;
    dialog.close();
    window.ProjectHome.start(project);
  });
  // "Novo" (e Ctrl+K) é uma conversa sem projeto: limpa antes de o início abrir
  document.addEventListener("click", event => {
    if (event.target.closest && event.target.closest("[data-new]") && homeProject) { homeProject = null; document.dispatchEvent(new CustomEvent("ia:workspace")); }
  }, true);
  document.addEventListener("ia:route", event => {
    if (event.detail.route === "inicio") markHome();
    else if (homeProject) { homeProject = null; document.dispatchEvent(new CustomEvent("ia:workspace")); }
  });

  /* ---- Ligações ---- */
  function renderAll() {
    if (homeProject && !state.data.projects.some(p => p.id === homeProject.id)) setHome(null);
    if (selectedId !== null && !current()) select(null);
    else if (selectedId === null) renderIndex();
    else renderDetail();
  }
  K.onChange(renderAll);
  dialog.addEventListener("close", () => composer.close());
  // os projetos aparecem na barra lateral desde a abertura do app
  K.loadSection("projects").then(() => K.loadSection("memories")).then(renderAll);
})();
