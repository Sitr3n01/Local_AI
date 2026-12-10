"use strict";
/*
 * Conversas guardadas na barra lateral: cada projeto abre a lista das conversas dele, e "Recentes"
 * fica com as que não têm projeto. Aqui também se abre uma conversa, se renomeia, se move para um
 * projeto, se apaga e se envia a mensagem que cria uma conversa nova. A página dos projetos fica nas
 * configurações (projetos.js), que escuta o evento "ia:conversations" para atualizar a lista dela.
 * O histórico mora no backend (conversas.db, com o texto e os anexos). Aqui só se lista, se abre e se
 * mostra; as miniaturas dos anexos vêm de anexos.js.
 * Todo texto entra no DOM por textContent (a CSP não deixa HTML montado por texto, atributo
 * style nem handler inline).
 * Carregado depois de painel.js e ligacao.js, que oferecem routes, mountThread(), toast(), icon()...
 */
(() => {
  const nav = document.querySelector("#sidebar");
  const recent = document.querySelector("#conversation-list");
  const projectList = document.querySelector("#project-list");
  const OPEN_KEY = "ia-sh.sidebar.projects";
  const menu = document.querySelector("#conversation-menu");
  const LIST_LIMIT = 100;
  let conversations = [];   // ConversationSummary (as otimistas levam pending: true)
  let menuTarget = null;    // id da conversa do menu aberto
  let editing = null;       // { id, kind: "rename" | "move" | "delete", busy } enquanto uma linha está em edição
  const changed = () => document.dispatchEvent(new CustomEvent("ia:conversations"));
  const projects = () => (window.MemoryKit && window.MemoryKit.state.data.projects) || [];
  // projetos abertos na barra lateral (guardados entre aberturas do app)
  const expanded = new Set((() => { try { return JSON.parse(localStorage.getItem(OPEN_KEY) || "[]"); } catch { return []; } })());
  const saveExpanded = () => { try { localStorage.setItem(OPEN_KEY, JSON.stringify([...expanded])); } catch { /* sem armazenamento */ } };

  function h(tag, attrs, ...children) {
    const el = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs || {})) {
      if (value === null || value === undefined || value === false) continue;
      if (key === "class") el.className = value;
      else if (key === "text") el.textContent = value;
      else el.setAttribute(key, value === true ? "" : String(value));
    }
    el.append(...children.flat().filter(child => child !== null && child !== undefined && child !== false));
    return el;
  }
  const routeOf = id => "c-" + id;
  const shorten = (text, max) => { const chars = [...String(text)]; return chars.length > max ? chars.slice(0, max - 1).join("") + "…" : chars.join(""); };
  /** Mesma regra do backend: uma linha só, até 60 caracteres. */
  function titleFromText(text) {
    const flat = String(text).split(/\s+/).map(word => word.replace(/[\u0000-\u001f\u007f-\u009f]/g, "")).filter(Boolean).join(" ");
    if (!flat) return "Nova conversa";
    const chars = [...flat];
    return chars.length <= 60 ? flat : chars.slice(0, 60).join("").trimEnd() + "…";
  }

  /* ---- Rotas das conversas ---- */
  function register(summary, extra) {
    const route = routeOf(summary.id);
    const known = routes[route] || { loaded: false };
    routes[route] = Object.assign(known, {
      view: summary.mode === "agent" ? "agente" : "conversa", title: summary.title, context: "Espaço pessoal",
      conversationId: summary.id, mode: summary.mode
    }, extra);
    if (activeRoute === route) document.querySelector("#page-title").textContent = summary.title;
    return route;
  }

  /* ---- Mensagens ---- */
  function messageNode(role, text, mode, attachments = []) {
    const user = role === "user";
    const markdown = !user; // as respostas, do chat e do agente, são Markdown (AgentAnswer)
    const body = h(markdown ? "div" : "p");
    if (!user) body.classList.add("message-answer");
    if (markdown) {
      body.classList.add("agent-answer");
      AgentAnswer.render(body, text);
    } else body.textContent = text;
    const article = h("article", { class: user ? "pg-msg pg-msg--user" : "pg-msg", "aria-label": user ? "Sua mensagem" : "Resposta do assistente" },
      user && attachments.length ? Attachments.strip(attachments) : null,
      // só anexos, sem texto: o balão fica só com as miniaturas
      user && attachments.length && !text ? null : body);
    if (!user) {
      article.append(h("div", { class: "message-actions" },
        h("button", { type: "button", class: "pg-icon-btn", "data-copy": true, "aria-label": "Copiar resposta" }, icon("#i-copy"))));
    }
    return article;
  }
  function load(route) {
    const info = routes[route];
    if (!info || info.loading) return;
    info.loading = true;
    Api.conversationGet(info.conversationId).then(detail => {
      info.loading = false; info.loaded = true;
      const nodes = detail.messages.map(message => messageNode(message.role, message.content, info.mode, message.attachments || []));
      if (mountedRoute === route) placeNodes(info.view, nodes); else threadCache.set(route, nodes);
      if (activeRoute === route) requestAnimationFrame(() => { const area = document.querySelector("#scroll-area"); area.scrollTop = area.scrollHeight; });
    }).catch(error => {
      info.loading = false; failure(error);
      conversations = conversations.filter(c => routeOf(c.id) !== route);
      if (activeRoute === route) navigate("inicio");
      forgetThread(route); render(); refreshConversations();
    });
  }
  conversationLoader = load;

  /** Envio dos compositores: no início cria uma conversa nova; numa conversa, continua a dela. */
  window.sendFromComposer = function sendFromComposer(text, attachments = []) {
    let route = activeRoute;
    let projectId = null;
    if (route === "inicio") {
      const now = Date.now();
      // aberto por "Nova conversa" num projeto: a conversa nasce nele
      const project = window.ProjectHome && window.ProjectHome.current();
      projectId = project ? project.id : null;
      const summary = { id: Api.newConversationId(), title: titleFromText(text || (attachments[0] && attachments[0].name) || ""), mode: mode === "Agente" ? "agent" : "chat",
        engine: null, model: null, projectId, createdAt: now, updatedAt: now, pending: true };
      route = register(summary, { loaded: true });
      threadCache.set(route, []);
      conversations.unshift(summary); render();
    } else if (!routes[route] || !["conversa", "agente"].includes(routes[route].view)) {
      toast("Abra uma conversa ou comece uma nova para enviar."); return false;
    } else if (!routes[route].loaded) {
      toast("Espere a conversa terminar de carregar."); return false;
    }
    const info = routes[route];
    const user = messageNode("user", text, info.mode, attachments);
    const reply = messageNode("assistant", "", info.mode);
    if (mountedRoute === route) placeNodes(info.view, [user, reply]);
    else threadCache.set(route, [...(threadCache.get(route) || []), user, reply]);
    navigate(route);
    startRun({ mode: info.mode, route, conversationId: info.conversationId, text, target: reply.querySelector(".message-answer"), projectId, attachments });
    return true;
  };

  /* ---- Barra lateral: projetos (com as conversas deles) e Recentes (as sem projeto) ----
   * Sem + no projeto (decisão do dono, 05/12): a conversa nasce nele pelo botão da pasta no modo
   * agente, por "Nova conversa" na página dele ou movida pelo menu dela. */
  /* ---- Busca na barra lateral: sem acento nem caixa; filtra as conversas dos projetos e os Recentes ---- */
  const searchToggle = document.querySelector("#nav-search-toggle");
  const searchBox = document.querySelector("#nav-search");
  const searchInput = document.querySelector("#nav-search-input");
  let query = "";
  const fold = text => String(text).normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  const matches = conversation => !query || fold(conversation.title).includes(query);
  function setSearch(open) {
    searchBox.hidden = !open;
    searchToggle.setAttribute("aria-expanded", String(open));
    if (open) searchInput.focus();
    else { searchInput.value = ""; if (query) { query = ""; if (!editing) render(); } }
  }
  searchToggle.addEventListener("click", () => setSearch(searchBox.hidden));
  searchInput.addEventListener("input", () => { query = fold(searchInput.value.trim()); if (!editing) render(); });
  searchInput.addEventListener("keydown", event => {
    if (event.key !== "Escape") return;
    event.preventDefault(); event.stopPropagation();
    setSearch(false); searchToggle.focus();
  });

  function render() {
    const known = new Set(projects().map(p => p.id));
    const loose = conversations.filter(c => (c.projectId == null || !known.has(c.projectId)) && matches(c));
    const groups = projects().map(projectGroup).filter(Boolean);
    // na busca, uma seção sem resultado sai da vista; sem nenhum, fica só o aviso embaixo do campo
    projectList.closest(".nav-section").hidden = Boolean(query) && !groups.length;
    recent.closest(".nav-section").hidden = Boolean(query) && !loose.length;
    document.querySelector("#nav-search-empty").hidden = !query || loose.length > 0 || groups.length > 0;
    recent.replaceChildren(...(loose.length ? loose.map(row) : query ? [] : [h("p", { class: "nav-empty", text: "Nenhuma conversa fora dos projetos." })]));
    projectList.replaceChildren(...(groups.length ? groups : query ? [] : [h("p", { class: "nav-empty", text: "Nenhum projeto ainda." })]));
    markCurrentRoute();
    markRunning();
  }
  /** A conversa que está respondendo (chat ou agente) ganha três pontos animados à direita do nome. */
  function markRunning() {
    nav.querySelectorAll(".conv-busy").forEach(mark => mark.remove());
    if (!activeRun) return;
    const link = nav.querySelector(`[data-conversation="${CSS.escape(activeRun.conversationId)}"] .pg-nav__item`);
    if (link) link.append(h("span", { class: "conv-busy", role: "img", "aria-label": "Respondendo" }));
  }
  document.addEventListener("ia:run", markRunning);
  /** O grupo do projeto na barra lateral; `null` quando a busca não acha o projeto nem conversas dele. */
  function projectGroup(project) {
    const all = conversations.filter(c => c.projectId === project.id);
    const items = all.filter(matches);
    if (query && !items.length && !fold(project.name).includes(query)) return null;
    const open = expanded.has(project.id) || Boolean(query && items.length);
    const listId = "prj-convs-" + project.id;
    const toggle = h("button", { type: "button", class: "pg-nav__item prj-toggle", "aria-expanded": String(open), "aria-controls": listId, title: project.summary ? project.name + " — " + project.summary : project.name },
      icon("#i-folder"), h("span", { class: "pg-nav__text", text: project.name }), icon("#i-chevron", "prj-toggle__chevron"));
    toggle.addEventListener("click", () => {
      if (expanded.has(project.id)) expanded.delete(project.id); else expanded.add(project.id);
      saveExpanded(); render();
      projectList.querySelector(`[data-project="${project.id}"] .prj-toggle`).focus();
    });
    const list = h("div", { class: "nav-list nav-sublist", id: listId, role: "group", "aria-label": "Conversas de " + project.name, hidden: !open },
      items.length ? items.map(row) : query ? [] : h("p", { class: "nav-empty", text: "Nenhuma conversa ainda." }));
    return h("div", { class: "prj-group", "data-project": project.id }, h("div", { class: "prj-row" }, toggle), list);
  }
  /** A conversa aberta fica à vista: o projeto dela abre na barra lateral. */
  function revealActive() {
    const info = routes[activeRoute];
    const conversation = info && info.conversationId && conversations.find(c => c.id === info.conversationId);
    if (!conversation || conversation.projectId == null || expanded.has(conversation.projectId)) return;
    expanded.add(conversation.projectId); saveExpanded(); if (!editing) render();
  }
  document.addEventListener("ia:route", revealActive);
  if (window.MemoryKit) window.MemoryKit.onChange(() => { if (!editing) render(); });
  function row(conversation) {
    if (editing && editing.id === conversation.id) {
      if (editing.kind === "rename") return renameRow(conversation);
      return editing.kind === "move" ? moveRow(conversation) : confirmRow(conversation);
    }
    const route = routeOf(conversation.id);
    const link = h("a", { class: "pg-nav__item", href: "#" + route, "data-chat-route": route, title: conversation.title },
      h("span", { class: "pg-nav__text", text: conversation.title }));
    const more = h("button", { type: "button", class: "pg-icon-btn conv-more", "aria-label": "Ações da conversa " + conversation.title,
      "aria-haspopup": "menu", "aria-expanded": "false" }, icon("#i-more"));
    more.addEventListener("click", () => openMenu(conversation.id, more));
    return h("div", { class: "conv-row", "data-conversation": conversation.id }, link, more);
  }
  function focusRow(id, selector) {
    const target = nav.querySelector(`[data-conversation="${CSS.escape(id)}"] ${selector}`);
    if (target) target.focus();
  }

  /* Menu de ações (renomear e apagar) */
  function openMenu(id, trigger) {
    if (menu.matches(":popover-open") && menuInvokers.get(menu.id) === trigger) { menu.hidePopover(); trigger.focus(); return; }
    menuTarget = id;
    menuInvokers.set(menu.id, trigger);
    // sem projetos, não há para onde mover
    menu.querySelector('[data-conversation-action="move"]').hidden = !projects().length;
    menu.dataset.align = "end";
    if (!menu.matches(":popover-open")) menu.showPopover({ source: trigger });
    positionMenu(menu, trigger);
    document.querySelectorAll(".conv-more").forEach(button => button.setAttribute("aria-expanded", String(button === trigger)));
    menuItems(menu)[0].focus();
  }
  menu.addEventListener("toggle", () => {
    if (!menu.matches(":popover-open")) document.querySelectorAll(".conv-more").forEach(button => button.setAttribute("aria-expanded", "false"));
  });
  menu.querySelectorAll("[data-conversation-action]").forEach(button => button.addEventListener("click", () => {
    const id = menuTarget; if (!id) return;
    menu.hidePopover();
    editing = { id, kind: button.dataset.conversationAction, busy: false };
    render();
    if (editing.kind === "rename") { const input = nav.querySelector(".conv-rename__input"); input.focus(); input.select(); }
    else if (editing.kind === "move") nav.querySelector(".conv-move__select").focus();
    else focusRow(id, "[data-conversation-cancel]");
  }));
  function stopEditing(id, focusSelector) {
    editing = null; render();
    if (focusSelector) focusRow(id, focusSelector);
  }

  /* Renomear, na própria linha */
  function renameRow(conversation) {
    const input = h("input", { class: "settings-input conv-rename__input", type: "text", value: conversation.title, maxlength: 100,
      "aria-label": "Novo título da conversa", autocomplete: "off", spellcheck: "false" });
    const form = h("form", { class: "conv-rename", "data-conversation": conversation.id, novalidate: true }, input);
    form.addEventListener("submit", event => { event.preventDefault(); commitRename(conversation, input.value); });
    input.addEventListener("keydown", event => {
      if (event.key === "Escape") { event.stopPropagation(); stopEditing(conversation.id, "a"); }
    });
    // perder o foco salva um título novo e não vazio; um igual ou vazio só sai da edição (Esc cancela)
    input.addEventListener("blur", () => setTimeout(() => {
      if (!editing || editing.id !== conversation.id || editing.kind !== "rename" || editing.busy) return;
      const title = input.value.trim();
      if (title && title !== conversation.title) commitRename(conversation, input.value, false);
      else stopEditing(conversation.id);
    }, 150));
    return form;
  }
  function commitRename(conversation, value, refocus = true) {
    const title = value.trim();
    if (!title) { toast("O título não pode ficar vazio."); return; }
    if (title === conversation.title) { stopEditing(conversation.id, "a"); return; }
    editing.busy = true;
    Api.conversationRename(conversation.id, title).then(saved => {
      conversation.title = saved;
      const route = routeOf(conversation.id);
      if (routes[route]) register(conversation);
      stopEditing(conversation.id, refocus ? "a" : undefined);
      changed();
    }).catch(error => { if (editing) editing.busy = false; failure(error); });
  }

  /* Mover para um projeto (ou tirar dele), na própria linha */
  function moveRow(conversation) {
    const select = h("select", { class: "settings-input conv-move__select", "aria-label": "Projeto da conversa" },
      h("option", { value: "", text: "Sem projeto" }),
      projects().map(p => h("option", { value: String(p.id), text: p.name })));
    select.value = conversation.projectId == null ? "" : String(conversation.projectId);
    const cancel = h("button", { type: "button", class: "pg-btn", "data-conversation-cancel": true, text: "Cancelar" });
    const confirm = h("button", { type: "submit", class: "pg-btn pg-btn--filled", text: "Mover" });
    const form = h("form", { class: "conv-confirm conv-move", "data-conversation": conversation.id, "aria-label": "Mover a conversa para um projeto", novalidate: true },
      select, cancel, confirm);
    form.addEventListener("submit", event => { event.preventDefault(); commitMove(conversation, select.value, confirm); });
    cancel.addEventListener("click", () => stopEditing(conversation.id, "a"));
    form.addEventListener("keydown", event => { if (event.key === "Escape") { event.stopPropagation(); stopEditing(conversation.id, "a"); } });
    return form;
  }
  /** Põe a conversa no projeto `projectId` (ou tira dela, com `null`). Devolve o projeto novo ou `null`. */
  function move(conversation, projectId) {
    return Api.conversationMove(conversation.id, projectId).then(saved => {
      conversation.projectId = saved.projectId;
      if (saved.projectId != null) { expanded.add(saved.projectId); saveExpanded(); }
      if (!editing) render();
      changed();
      return projects().find(p => p.id === saved.projectId) || null;
    });
  }
  function commitMove(conversation, value, button) {
    const projectId = value === "" ? null : Number(value);
    if (projectId === (conversation.projectId == null ? null : conversation.projectId)) { stopEditing(conversation.id, "a"); return; }
    editing.busy = true; button.disabled = true;
    move(conversation, projectId).then(project => {
      stopEditing(conversation.id, "a");
      toast(project ? `Conversa movida para ${project.name}.` : "Conversa tirada do projeto.");
    }).catch(error => { if (editing) editing.busy = false; button.disabled = false; failure(error); });
  }
  window.Conversations = {
    /** O resumo guardado da conversa `id`, ou `null`. */
    byId: id => conversations.find(c => c.id === id) || null,
    move
  };

  /* Apagar, com confirmação na própria linha */
  function confirmRow(conversation) {
    const cancel = h("button", { type: "button", class: "pg-btn", "data-conversation-cancel": true, text: "Cancelar" });
    const confirm = h("button", { type: "button", class: "pg-btn pg-btn--filled", text: "Apagar" });
    const group = h("div", { class: "conv-confirm", role: "group", "data-conversation": conversation.id, "aria-label": "Confirmar a exclusão da conversa" },
      h("span", { class: "conv-confirm__text", text: `Apagar “${shorten(conversation.title, 40)}”? Isso não pode ser desfeito.` }), cancel, confirm);
    cancel.addEventListener("click", () => stopEditing(conversation.id, "a"));
    confirm.addEventListener("click", () => remove(conversation, confirm));
    group.addEventListener("keydown", event => { if (event.key === "Escape") { event.stopPropagation(); stopEditing(conversation.id, "a"); } });
    return group;
  }
  function remove(conversation, button) {
    button.disabled = true;
    if (activeRun && activeRun.conversationId === conversation.id) stopRun();
    Api.conversationDelete(conversation.id).then(() => {
      const route = routeOf(conversation.id);
      conversations = conversations.filter(c => c.id !== conversation.id);
      editing = null;
      if (activeRoute === route) navigate("inicio");
      forgetThread(route);
      render();
      toast("Conversa apagada.");
      changed();
    }).catch(error => { button.disabled = false; failure(error); });
  }

  /* Atualização a partir do backend */
  window.refreshConversations = function refreshConversations() {
    return Api.conversationList(LIST_LIMIT).then(list => {
      // o backend já tira as conversas do Llama Chat (llama-*) antes do limite
      const running = activeRun && activeRun.conversationId;
      const kept = conversations.filter(c => c.pending && c.id === running && !list.some(x => x.id === c.id));
      conversations = [...kept, ...list];
      list.forEach(summary => register(summary));
      if (!editing) render();
      revealActive();
      changed();
      // Aberto já no endereço de uma conversa (a janela recarregou): a rota só existe agora. Sem isso,
      // a tela fica no início e clicar nessa conversa não faz nada, porque o endereço não muda.
      const wanted = location.hash.slice(1);
      if (wanted.startsWith("c-") && wanted !== activeRoute) {
        if (routes[wanted]) show(wanted); else history.replaceState(null, "", "#" + activeRoute);
      }
    }).catch(() => {});
  };

  /* ---- Início ---- */
  render();
  refreshConversations();
})();
