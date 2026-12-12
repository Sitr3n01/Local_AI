"use strict";
/*
 * Memória, no jeito dos assistentes conhecidos (ChatGPT, Claude, Gemini), dentro das
 * Configurações, sem página própria:
 * - Memória → "Memórias salvas": lista com busca e um campo rápido (a primeira linha vira o título);
 * - Memória → "Histórico de acesso": a auditoria, só de leitura, recolhida;
 * - o pedido de leitura de um agente aparece no compositor (ligacao.js), não aqui.
 * O perfil ("Sobre você") é editado em Personalização (personalizacao.js). Só o app escreve no
 * banco; a auditoria só se lê. Todo texto entra no DOM por textContent (a CSP não deixa HTML
 * montado por texto, atributo style nem handler inline).
 * Também oferece window.MemoryKit (estado, cartão de memória e compositor) para projetos.js e
 * personalizacao.js. Carregado depois de ligacao.js, que oferece toast(), failure(), icon(),
 * navigate() e Api.
 */
(() => {
  // os blocos ficam nos painéis das configurações (Personalização, Memória e Projetos)
  const page = document;
  const state = {
    data: { profile: [], projects: [], memories: [], audit: [] },
    loaded: { profile: false, projects: false, memories: false, audit: false },
    errors: { profile: "", projects: "", memories: "", audit: "" },
    query: "", refreshing: null, lastRefresh: 0
  };
  const listeners = new Set();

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
  const message = error => typeof error === "string" ? error : (error && error.message) || "Algo deu errado.";
  const shorten = (text, max) => { const chars = [...String(text)]; return chars.length > max ? chars.slice(0, max - 1).join("") + "…" : chars.join(""); };
  const normalize = text => String(text).normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
  function formatTime(iso) {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return String(iso);
    return date.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
  }
  /** "hoje", "ontem", "há 3 dias" ou a data, como nas listas dos assistentes. */
  function whenText(iso) {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return "";
    const days = Math.floor((new Date().setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / 86400000);
    if (days <= 0) return "hoje";
    if (days === 1) return "ontem";
    if (days < 7) return `há ${days} dias`;
    return date.toLocaleDateString("pt-BR", { day: "numeric", month: "short" });
  }
  function projectName(id) {
    if (id === null || id === undefined) return "";
    const project = state.data.projects.find(item => item.id === id);
    return project ? project.name : "";
  }
  const iconButton = (href, label) => h("button", { type: "button", class: "pg-icon-btn mem-icon-btn", "aria-label": label, title: label }, icon(href));

  /* ---- Carregar ---- */
  const loaders = {
    profile: () => Api.profileGet(), projects: () => Api.projectList(),
    memories: () => Api.memoryList(), audit: () => Api.auditRecent(100)
  };
  function loadSection(name) {
    return loaders[name]().then(rows => {
      state.data[name] = rows; state.errors[name] = ""; state.loaded[name] = true;
    }).catch(error => {
      state.errors[name] = message(error); state.loaded[name] = true;
    });
  }
  function notify() { renderAll(); listeners.forEach(fn => fn()); }
  function refresh(force) {
    if (state.refreshing) return state.refreshing;
    if (!force && Date.now() - state.lastRefresh < 1500) return Promise.resolve();
    state.refreshing = Promise.all(Object.keys(loaders).map(loadSection)).then(() => {
      state.lastRefresh = Date.now(); state.refreshing = null; notify();
    });
    return state.refreshing;
  }
  /** Recarrega só o que mudou e avisa a todos. */
  const reload = (...names) => Promise.all(names.map(loadSection)).then(notify);

  function setState(el, text, retry) {
    el.replaceChildren();
    el.hidden = !text;
    el.dataset.kind = retry ? "error" : "info";
    if (!text) return;
    el.append(text);
    if (retry) {
      const again = h("button", { type: "button", class: "pg-btn", text: "Tentar de novo" });
      again.addEventListener("click", () => { setState(el, "Carregando…"); retry(); });
      el.append(" ", again);
    }
  }

  /* ---- Cartão de memória (aqui e nos projetos) ---- */
  let confirming = null; // id da memória cuja exclusão espera confirmação
  /**
   * Uma memória salva: título, texto, projeto, etiquetas e quando mudou. As ações aparecem no
   * hover e no foco; apagar pede confirmação no próprio cartão.
   */
  function noteCard(note, { onEdit, showProject = true, rerender }) {
    const li = h("li", { class: "mem-note", "data-key": String(note.id) });
    const meta = h("div", { class: "mem-note__meta" });
    const project = showProject && projectName(note.projectId);
    if (project) {
      // o projeto mora nas configurações (Projetos): o chip abre a página dele lá
      const chip = h("button", { type: "button", class: "mem-chip", title: "Abrir o projeto" }, icon("#i-folder"), project);
      chip.addEventListener("click", () => window.ProjectSettings && window.ProjectSettings.open(note.projectId));
      meta.append(chip);
    }
    if (note.tags) meta.append(h("span", { text: note.tags.split(/\s+/).filter(Boolean).map(tag => "#" + tag).join(" ") }));
    meta.append(h("time", { datetime: note.updatedAt, title: "Alterada em " + formatTime(note.updatedAt), text: whenText(note.updatedAt) }));
    li.append(h("div", { class: "mem-note__main" },
      h("strong", { class: "mem-note__title", text: note.title }),
      note.body ? h("p", { class: "mem-note__body", text: note.body }) : null, meta));
    if (confirming === note.id) {
      const cancel = h("button", { type: "button", class: "pg-btn mem-btn", text: "Cancelar" });
      const confirm = h("button", { type: "button", class: "pg-btn pg-btn--filled mem-btn", text: "Apagar" });
      const group = h("div", { class: "mem-confirm", role: "group", "aria-label": "Confirmar a exclusão da memória" },
        h("span", { class: "mem-confirm__text", text: "Apagar esta memória? Não dá para desfazer." }), cancel, confirm);
      cancel.addEventListener("click", () => { confirming = null; rerender(); });
      confirm.addEventListener("click", () => {
        confirm.disabled = true;
        Api.memoryDelete(note.id).then(() => { confirming = null; toast("Memória apagada."); return reload("memories"); })
          .catch(problem => { confirm.disabled = false; failure(message(problem)); });
      });
      group.addEventListener("keydown", event => { if (event.key === "Escape") { event.stopPropagation(); cancel.click(); } });
      li.dataset.confirming = "true";
      li.append(group);
      queueMicrotask(() => cancel.focus());
    } else {
      const edit = iconButton("#i-pencil", "Editar " + note.title);
      const del = iconButton("#i-trash", "Apagar " + note.title);
      edit.addEventListener("click", () => onEdit(note));
      del.addEventListener("click", () => { confirming = note.id; rerender(); });
      li.append(h("div", { class: "mem-note__actions" }, edit, del));
    }
    return li;
  }

  /**
   * O campo rápido de uma memória, aberto acima da lista: a primeira linha vira o título e o resto,
   * o texto. Serve para criar e para editar. `fixedProject()` devolve o projeto da página (projetos)
   * ou `null` (a memória escolhe o projeto num seletor).
   */
  function createComposer(slot, { fixedProject = null } = {}) {
    const text = h("textarea", { class: "settings-input mem-compose__text", rows: 3, maxlength: 8200,
      placeholder: "O que o modelo deve lembrar? A primeira linha vira o título.", "aria-label": "Texto da memória" });
    const select = h("select", { "aria-label": "Projeto da memória" });
    const tags = h("input", { class: "settings-input", type: "text", maxlength: 200, autocomplete: "off", spellcheck: "false",
      placeholder: "Etiquetas, separadas por espaço", "aria-label": "Etiquetas" });
    const error = h("p", { class: "settings-error mem-error", role: "alert", hidden: true });
    const heading = h("p", { class: "mem-compose__heading" });
    const save = h("button", { type: "submit", class: "pg-btn pg-btn--filled", text: "Salvar" });
    const cancel = h("button", { type: "button", class: "pg-btn", text: "Cancelar" });
    const more = h("div", { class: "mem-compose__more" },
      fixedProject ? null : h("div", { class: "select-wrap" }, select, icon("#i-chevron")), tags);
    const form = h("form", { class: "mem-card mem-compose", novalidate: true, hidden: true },
      heading, text, more, error, h("div", { class: "mem-actions" }, cancel, save));
    slot.replaceChildren(form);
    let editing = null;
    function fillProjects(current) {
      if (fixedProject) return;
      select.replaceChildren(new Option("Sem projeto", ""), ...state.data.projects.map(p => new Option(p.name, String(p.id))));
      select.value = current == null ? "" : String(current);
      if (select.value !== (current == null ? "" : String(current))) select.value = "";
    }
    function open(note) {
      editing = note || null;
      heading.textContent = note ? "Editar memória" : "Nova memória";
      text.value = note ? note.title + (note.body ? "\n" + note.body : "") : "";
      tags.value = note ? note.tags : "";
      fillProjects(note ? note.projectId : null);
      error.hidden = true; save.disabled = false;
      form.hidden = false;
      text.focus();
      form.scrollIntoView({ block: "nearest" });
    }
    function close() { form.hidden = true; editing = null; }
    cancel.addEventListener("click", close);
    form.addEventListener("keydown", event => { if (event.key === "Escape") { event.stopPropagation(); close(); } });
    text.addEventListener("keydown", event => { if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) { event.preventDefault(); form.requestSubmit(); } });
    form.addEventListener("submit", event => {
      event.preventDefault();
      const all = text.value.trim();
      if (!all) { error.hidden = false; error.textContent = "Escreva o que o modelo deve lembrar."; text.focus(); return; }
      const lines = all.split(/\r?\n/);
      let title = lines[0].trim();
      let body = lines.slice(1).join("\n").trim();
      if ([...title].length > 200) { body = all; title = shorten(title, 80); }
      const projectId = fixedProject ? fixedProject() : (select.value === "" ? null : Number(select.value));
      save.disabled = true;
      Api.memorySave({ id: editing ? editing.id : null, title, body, tags: tags.value, projectId }).then(() => {
        toast(editing ? "Memória atualizada." : "Memória salva.");
        close();
        return reload("memories");
      }).catch(problem => { save.disabled = false; error.hidden = false; error.textContent = message(problem); });
    });
    return { open, close, get isOpen() { return !form.hidden; } };
  }

  /* ---- Memórias salvas ---- */
  const list = page.querySelector("#mem-list");
  const listState = page.querySelector('[data-mem-state="memories"]');
  const composer = createComposer(page.querySelector("#mem-composer-slot"));
  function renderMemories() {
    list.replaceChildren();
    if (!state.loaded.memories) { setState(listState, "Carregando…"); return; }
    if (state.errors.memories) { setState(listState, state.errors.memories, () => reload("memories")); return; }
    let items = state.data.memories;
    if (state.query) {
      const query = normalize(state.query);
      items = items.filter(item => normalize(item.title + " " + item.body + " " + item.tags + " " + projectName(item.projectId)).includes(query));
    }
    if (!items.length) {
      setState(listState, state.data.memories.length ? "Nenhuma memória encontrada para essa busca." : "Nenhuma memória ainda. Guarde o que você quer que um agente lembre: uma decisão, uma preferência, uma ideia para depois.");
      return;
    }
    setState(listState, "");
    items.forEach(note => list.append(noteCard(note, { onEdit: composer.open, rerender: renderMemories })));
  }
  page.querySelector("#mem-new").addEventListener("click", () => composer.open(null));
  page.querySelector("#mem-search").addEventListener("input", event => { state.query = event.target.value; renderMemories(); });

  /* ---- Histórico de acesso (só leitura) ---- */
  const history = page.querySelector("#mem-history");
  const auditList = history.querySelector('[data-mem-list="audit"]');
  const auditState = history.querySelector('[data-mem-state="audit"]');
  const scopeLabels = { profile: "o perfil", projects: "os projetos", memories: "as memórias" };
  const decisionLabels = {
    allow_once: "Permitido uma vez", allow_session: "Permitido na sessão", allow_session_cached: "Permitido (já permitido na sessão)",
    deny: "Negado", deny_timeout: "Negado: sem resposta", deny_bad_token: "Negado: pedido inválido",
    deny_malformed: "Negado: pedido inválido", deny_session_gone: "Negado: sessão encerrada",
    delivery_unconfirmed: "Entrega não confirmada"
  };
  function decisionInfo(decision) {
    const label = decisionLabels[decision] || (decision.startsWith("delivered_") ? "Aviso de entrega ignorado" : decision || "Sem decisão");
    const outcome = decision.startsWith("allow") ? "allowed" : decision.startsWith("deny") ? "denied" : "other";
    return { label, outcome };
  }
  function deliveredChip(scope, id) {
    let text = id; let title = id;
    if (scope === "memories" && /^\d+$/.test(id)) {
      const note = state.data.memories.find(item => String(item.id) === id);
      if (note) { text = shorten(note.title, 32); title = `${note.title} (#${id})`; }
      else if (state.loaded.memories && !state.errors.memories) { text = `#${id} (apagada)`; title = `Memória ${id}, que já foi apagada`; }
      else text = "#" + id;
    } else if (scope === "projects" && /^\d+$/.test(id)) {
      const project = state.data.projects.find(item => String(item.id) === id);
      if (project) { text = shorten(project.name, 32); title = `${project.name} (#${id})`; }
      else text = "#" + id;
    }
    return h("li", { class: "mem-id", title, text });
  }
  function renderAudit() {
    auditList.replaceChildren();
    if (!state.loaded.audit) { setState(auditState, "Carregando…"); return; }
    if (state.errors.audit) { setState(auditState, state.errors.audit, () => reload("audit")); return; }
    if (!state.data.audit.length) { setState(auditState, "Nenhuma leitura registrada ainda. Quando um agente pedir sua memória, o pedido aparece aqui."); return; }
    setState(auditState, "");
    state.data.audit.forEach(row => {
      const info = decisionInfo(row.decision);
      const badge = h("span", { class: "pg-badge mem-outcome", "data-outcome": info.outcome }, info.outcome === "other" ? null : icon(info.outcome === "allowed" ? "#i-check" : "#i-close"), info.label);
      const scope = scopeLabels[row.scope] || `um escopo inválido (${shorten(row.scope, 24)})`;
      const what = h("p", { class: "mem-audit__what" }, `Pediu ler ${scope} com `, h("span", { class: "pg-mono mem-code", text: row.action || "—" }), row.query ? ` · busca “${shorten(row.query, 120)}”` : "");
      const li = h("li", { class: "mem-item mem-audit", "data-outcome": info.outcome },
        h("div", { class: "mem-audit__head" }, badge, h("strong", { class: "mem-audit__who", text: row.subject || "Quem pediu: desconhecido" }), h("time", { datetime: row.at, text: formatTime(row.at) })),
        what);
      if (row.resultIds.length) {
        const shown = row.resultIds.slice(0, 12);
        const rest = row.resultIds.length - shown.length;
        const ids = h("ul", { class: "mem-ids", "aria-label": `Entregue: ${row.resultIds.length}` }, shown.map(id => deliveredChip(row.scope, id)));
        if (rest > 0) ids.append(h("li", { class: "mem-id", text: `+${rest}` }));
        li.append(h("div", { class: "mem-audit__result" }, h("span", { class: "mem-audit__label", text: "Entregue" }), ids));
      } else if (info.outcome === "allowed") {
        li.append(h("p", { class: "mem-item__meta", text: "Nenhum resultado registrado para esta leitura." }));
      }
      auditList.append(li);
    });
  }
  history.querySelector("#mem-audit-refresh").addEventListener("click", () => {
    setState(auditState, "Atualizando…");
    reload("audit").then(() => toast("Histórico atualizado."));
  });

  /* ---- Contagens nos títulos ---- */
  function renderCounts() {
    Object.keys(state.data).forEach(name => {
      const known = state.loaded[name] && !state.errors[name];
      const n = state.data[name].length;
      document.querySelectorAll(`[data-mem-count="${name}"]`).forEach(el => { el.textContent = known && n ? " · " + n : ""; });
    });
  }
  function renderAll() {
    renderCounts();
    renderMemories();
    renderAudit();
  }

  /* ---- Ligações ---- */
  // recarrega ao abrir os painéis da memória e dos projetos nas configurações
  const panels = ["#settings-memoria", "#settings-personalizacao", "#settings-projetos"].map(id => document.querySelector(id));
  const panelOpen = () => dialog.open && panels.some(panel => !panel.hidden);
  panels.forEach(panel => new MutationObserver(() => { if (panelOpen()) refresh(false); }).observe(panel, { attributes: true, attributeFilter: ["hidden"] }));
  dialog.addEventListener("close", () => composer.close());

  window.MemoryKit = {
    state, refresh, reload, loadSection, noteCard, createComposer, projectName, formatTime, whenText, message, h, setState,
    /** Chama `fn` sempre que os dados da memória mudam. */
    onChange: fn => listeners.add(fn)
  };
  renderAll();
  if (panelOpen()) refresh(true);
})();
