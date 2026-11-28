"use strict";
const app = document.querySelector("#app");
const dialog = document.querySelector("#settings-dialog");
const routes = {
  inicio: { view: "inicio", title: "Nova conversa", context: "Espaço pessoal" },
  conversa: { view: "conversa", title: "Pensar a interface do projeto", context: "Espaço pessoal" },
  agente: { view: "agente", title: "Revisar o projeto IA_SH_2", context: "Projeto IA_SH_2", project: true },
  plano: { view: "conversa", title: "Um plano para a próxima versão", context: "Projeto IA_SH_2", project: true,
    question: "Como podemos organizar a próxima versão do IA_SH_2?",
    answer: "Podemos organizar o trabalho em três etapas: consolidar a interface, conectar os fluxos ao ambiente local e validar o uso com um projeto real. Esta conversa reúne as decisões e os próximos passos do IA_SH_2." },
  referencias: { view: "conversa", title: "Organizar minhas referências", context: "Espaço pessoal",
    question: "Me ajude a organizar minhas referências.",
    answer: "Podemos reunir suas referências por assunto, registrar a ideia central de cada uma e indicar como elas se relacionam. Adicione uma referência ou descreva o tema que você quer explorar." },
  motores: { view: "conversa", title: "Comparar os motores de agente", context: "Espaço pessoal",
    question: "O que devo observar ao comparar motores de agente?",
    answer: "Podemos comparar a clareza das propostas, o controle sobre as ações, o tratamento de falhas e a integração com o projeto. Esta é uma conversa ilustrativa; nenhum motor foi executado ou medido nesta prévia." },
  memoria: { view: "memoria", title: "Sua memória", context: "Espaço pessoal" }
};
let activeRoute = "inicio";
let focusHomeOnShow = false;
const conversationDrafts = new Map();
const thread = document.querySelector("#chat-messages");
const threadTemplate = thread.cloneNode(true);
const conversationThreads = new Map();
let mountedThread = "conversa";
const homeInput = document.querySelector("#home-input");
const threadInput = document.querySelector("#thread-input");
let mode = "Chat";
let effort = "medium";
let toastTimer;
let attachment = null;
const menuInvokers = new Map();
function toast(message) {
  const el = document.querySelector("#toast");
  el.textContent = message; el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 4200);
}
function closeNavigation() {
  app.classList.remove("nav-open");
  document.querySelector("#nav-scrim").hidden = true;
  document.querySelector("#open-nav").setAttribute("aria-expanded", "false");
}
function renderConversation(route) {
  if (mountedThread === route) return;
  conversationThreads.set(mountedThread, [...thread.childNodes]);
  if (!conversationThreads.has(route)) {
    const sample = threadTemplate.cloneNode(true);
    sample.querySelector(".pg-msg--user p").textContent = routes[route].question;
    const assistant = sample.querySelector(".pg-msg:not(.pg-msg--user)");
    const heading = assistant.querySelector(".assistant-heading");
    const actions = assistant.querySelector(".message-actions");
    const answer = document.createElement("p"); answer.textContent = routes[route].answer;
    assistant.replaceChildren(heading, answer, actions);
    conversationThreads.set(route, [...sample.childNodes]);
  }
  thread.replaceChildren(...conversationThreads.get(route));
  mountedThread = route;
}
function expandProject(expanded) {
  document.querySelector("#project-info").setAttribute("aria-expanded", String(expanded));
  document.querySelector("#project-conversations").hidden = !expanded;
}
function show(route) {
  if (!Object.hasOwn(routes, route)) route = "inicio";
  if (route !== activeRoute) {
    if (["conversa", "agente"].includes(routes[activeRoute].view)) conversationDrafts.set(activeRoute, threadInput.value);
    threadInput.value = conversationDrafts.get(route) || "";
  }
  activeRoute = route;
  const { view, title, context, project } = routes[route];
  app.dataset.view = view;
  document.querySelectorAll(".view").forEach(el => { el.hidden = el.dataset.view !== view; });
  document.querySelector("#page-title").textContent = title;
  document.querySelector("#page-context").textContent = context;
  document.querySelectorAll("[data-chat-route]").forEach(link => {
    if (link.dataset.chatRoute === route) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  });
  document.querySelector("#project-info").dataset.current = String(Boolean(project));
  if (project) expandProject(true);
  if (view === "conversa") renderConversation(route);
  document.querySelector("#conversation-footer").hidden = !["agente", "conversa"].includes(view);
  if (view === "agente" || view === "conversa") setMode(view === "agente" ? "Agente" : "Chat");
  threadInput.placeholder = view === "agente" ? "Acrescente uma instrução para o agente" : "Continue a conversa";
  closeNavigation();
  document.querySelector("#scroll-area").scrollTop = 0;
  updateForms();
  if (route === "inicio" && focusHomeOnShow) { focusHomeOnShow = false; homeInput.focus(); }
}
window.addEventListener("hashchange", () => show(location.hash.slice(1)));
function navigate(view) { if (location.hash === "#" + view) show(view); else location.hash = view; }
show(location.hash.slice(1));
function updateForms() {
  document.querySelectorAll(".pg-composer").forEach(form => {
    form.querySelector('[type="submit"]').disabled = !form.querySelector("textarea").value.trim();
  });
}
function setMode(value) {
  mode = value;
  document.querySelectorAll("[data-composer-mode]").forEach(trigger => {
    trigger.dataset.mode = value;
    trigger.querySelector(".mode-name").textContent = value;
    trigger.setAttribute("aria-label", "Escolher modo: " + value);
  });
  document.querySelectorAll("[data-mode-option]").forEach(option => {
    const selected = option.dataset.modeOption === value;
    option.setAttribute("aria-checked", String(selected));
    option.tabIndex = -1;
  });
}
document.querySelectorAll("[data-mode-option]").forEach(option => {
  option.addEventListener("click", () => {
    setMode(option.dataset.modeOption);
    closeComposerMenu("#mode-menu");
  });
});
function positionMenu(menu, trigger) {
  if (menu.id === "resources-menu") {
    const glass = trigger.closest(".ahri-dock");
    // O formulário não anima: a escala de entrada do vidro não desloca o painel.
    const composer = glass.closest(".ahri-composer").getBoundingClientRect();
    const dock = { left: composer.left, top: composer.top, width: composer.width,
      bottom: composer.top + glass.offsetHeight };
    const gap = 8;
    const edge = 8;
    menu.style.width = dock.width + "px";
    menu.style.maxHeight = (innerHeight - edge * 2) + "px";
    menu.dataset.compact = String(dock.width < 560);
    const naturalHeight = menu.getBoundingClientRect().height;
    const above = Math.max(0, dock.top - gap - edge);
    const below = Math.max(0, innerHeight - dock.bottom - gap - edge);
    const opensBelow = below >= naturalHeight || below > above;
    menu.style.maxHeight = (opensBelow ? below : above) + "px";
    const height = menu.getBoundingClientRect().height;
    menu.style.left = dock.left + "px";
    menu.style.top = (opensBelow ? dock.bottom + gap : dock.top - gap - height) + "px";
    return;
  }
  const anchor = trigger.getBoundingClientRect();
  const bounds = menu.getBoundingClientRect();
  const below = anchor.bottom + 8;
  let top = below + bounds.height <= innerHeight - 16 ? below : Math.max(16, anchor.top - bounds.height - 8);
  let left = menu.dataset.align === "end" ? anchor.right - bounds.width : anchor.left;
  if (["effort-menu", "appearance-menu"].includes(menu.id)) {
    const parent = trigger.closest(".composer-menu").getBoundingClientRect();
    const rightFits = parent.right + 8 + bounds.width <= innerWidth - 16;
    const leftFits = parent.left - bounds.width - 8 >= 16;
    menu.dataset.overlay = String(!rightFits && !leftFits);
    left = rightFits ? parent.right + 8 : leftFits ? parent.left - bounds.width - 8 : parent.left;
    top = rightFits || leftFits ? anchor.top : parent.top;
    top = Math.max(16, Math.min(top, innerHeight - menu.getBoundingClientRect().height - 16));
  }
  menu.style.left = Math.max(16, Math.min(left, innerWidth - bounds.width - 16)) + "px";
  menu.style.top = top + "px";
}
function menuItems(menu) {
  return [...menu.querySelectorAll('[role="menuitemradio"], [role="menuitem"]')]
    .filter(item => item.closest(".composer-menu") === menu && item.getClientRects().length);
}
document.querySelectorAll(".composer-menu").forEach(menu => {
  const triggers = [...document.querySelectorAll('[popovertarget="' + menu.id + '"]')];
  triggers.forEach(trigger => {
    function openMenu() {
      menuInvokers.set(menu.id, trigger);
      if (!menu.matches(":popover-open")) menu.showPopover({ source: trigger });
      positionMenu(menu, trigger);
      triggers.forEach(button => button.setAttribute("aria-expanded", String(button === trigger)));
      const options = menuItems(menu);
      (options.find(item => item.getAttribute("aria-checked") === "true") || options[0]).focus();
    }
    trigger.addEventListener("click", event => {
      event.preventDefault();
      if (menu.matches(":popover-open") && menuInvokers.get(menu.id) === trigger) { menu.hidePopover(); trigger.focus(); }
      else openMenu();
    });
    trigger.addEventListener("keydown", event => {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); openMenu(); }
    });
  });
  menu.addEventListener("toggle", () => {
    triggers.forEach(trigger => trigger.setAttribute("aria-expanded", String(menu.matches(":popover-open") && menuInvokers.get(menu.id) === trigger)));
  });
  menu.addEventListener("keydown", event => {
    if (event.target.closest(".composer-menu") !== menu) return;
    if (event.key === "Escape" || (["effort-menu", "appearance-menu"].includes(menu.id) && event.key === "ArrowLeft")) {
      event.preventDefault(); event.stopPropagation(); menu.hidePopover(); menuInvokers.get(menu.id).focus(); return;
    }
    if (event.key === "ArrowRight" && document.activeElement.getAttribute("aria-haspopup") === "menu") {
      event.preventDefault(); document.activeElement.click(); return;
    }
    const options = menuItems(menu);
    const index = options.indexOf(document.activeElement);
    let next;
    if (event.key === "ArrowDown") next = (index + 1) % options.length;
    if (event.key === "ArrowUp") next = (index - 1 + options.length) % options.length;
    if (event.key === "Home") next = 0;
    if (event.key === "End") next = options.length - 1;
    if (next !== undefined) { event.preventDefault(); options[next].focus(); }
  });
});
function closeComposerMenu(menuId, triggerId) {
  const menu = document.querySelector(menuId);
  menu.hidePopover();
  (triggerId ? document.querySelector(triggerId) : menuInvokers.get(menu.id)).focus();
}
document.querySelectorAll("[data-engine-option]").forEach(option => option.addEventListener("click", () => {
  const select = document.querySelector("#engine-select");
  const chosen = [...select.options].find(item => item.value === option.dataset.engineOption);
  if (!chosen || chosen.disabled) return;
  select.value = chosen.value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  closeComposerMenu("#engine-menu");
}));

document.querySelectorAll("[data-model-option]").forEach(option => option.addEventListener("click", () => {
  document.querySelector("#model-select").value = option.dataset.modelOption;
  syncEnvironment(); closeComposerMenu("#model-menu");
}));
document.querySelectorAll("[data-effort-option]").forEach(option => option.addEventListener("click", () => {
  effort = option.dataset.effortOption;
  const name = { low: "Baixo", medium: "Médio", high: "Alto" }[effort];
  document.querySelector("#effort-name").textContent = name;
  document.querySelector("#model-effort").setAttribute("aria-label", "Esforço: " + name);
  document.querySelectorAll("[data-effort-option]").forEach(item => item.setAttribute("aria-checked", String(item.dataset.effortOption === effort)));
  closeComposerMenu("#effort-menu", "#model-effort");
}));
document.querySelector("[data-effort-back]").addEventListener("click", () => closeComposerMenu("#effort-menu", "#model-effort"));
const resourceDescriptions = {
  files: ["Adicionar imagens e arquivos", "Selecione imagens, PDFs e documentos do seu computador para acompanhar a mensagem.", "#i-attach"],
  cloud: ["Arquivos da nuvem", "Reúna documentos de seus serviços de armazenamento sem sair da conversa.", "#i-cloud"],
  plugins: ["Usar um plugin", "Conecte ferramentas e serviços para ampliar o que você pode fazer na conversa.", "#i-plugin"],
  project: ["Trabalhar em um projeto", "Reúna arquivos, instruções e conversas em um único espaço de trabalho.", "#i-folder"],
  research: ["Pesquisa aprofundada", "Explore uma pergunta em várias etapas e organize as referências encontradas.", "#i-search"],
  council: ["Conselho de modelos", "Compare perspectivas de diferentes modelos sobre a mesma pergunta.", "#i-mark"],
  skills: ["Skills", "Use habilidades especializadas para tarefas e fluxos de trabalho recorrentes.", "#i-book"]
};
document.querySelectorAll("[data-resource]").forEach(item => {
  function previewResource() {
    const [title, description, icon] = resourceDescriptions[item.dataset.resource];
    document.querySelector("#resource-title").textContent = title;
    document.querySelector("#resource-description").textContent = description;
    document.querySelector("#resource-icon").setAttribute("href", icon);
    document.querySelector("#resource-availability").hidden = item.dataset.resource === "files";
    document.querySelectorAll("[data-resource]").forEach(option => { option.dataset.preview = String(option === item); });
  }
  item.addEventListener("pointerenter", previewResource);
  item.addEventListener("focus", previewResource);
  item.addEventListener("click", event => { if (item.getAttribute("aria-disabled") === "true") { event.preventDefault(); previewResource(); } });
});
function closeComposerMenus() {
  [...document.querySelectorAll(".composer-menu:popover-open")].reverse().forEach(menu => { if (menu.matches(":popover-open")) menu.hidePopover(); });
}

document.querySelectorAll("[data-account-route]").forEach(button => button.addEventListener("click", () => {
  closeComposerMenus();
  navigate(button.dataset.accountRoute);
  document.querySelector("#main").focus();
}));
document.querySelector("[data-theme-back]").addEventListener("click", () => closeComposerMenu("#appearance-menu"));
document.querySelector("#scroll-area").addEventListener("scroll", closeComposerMenus);
window.addEventListener("resize", closeComposerMenus);
document.querySelectorAll("[data-new]").forEach(el => el.addEventListener("click", () => {
  homeInput.value = ""; setMode("Chat"); focusHomeOnShow = true; navigate("inicio");
}));
document.querySelectorAll("[data-prompt]").forEach(el => el.addEventListener("click", () => {
  homeInput.value = el.dataset.prompt; setMode(el.hasAttribute("data-agent") ? "Agente" : "Chat"); updateForms(); homeInput.focus();
}));
document.querySelectorAll(".pg-composer textarea").forEach(el => {
  el.addEventListener("input", updateForms);
  el.addEventListener("keydown", event => {
    const ctrlEnter = document.querySelector("#send-shortcut").value === "ctrl-enter";
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing && (!ctrlEnter || event.ctrlKey || event.metaKey)) { event.preventDefault(); el.form.requestSubmit(); }
  });
});
function addMessage(text) {
  const thread = document.querySelector("#chat-messages");
  const user = document.createElement("article");
  user.className = "pg-msg pg-msg--user";
  const p = document.createElement("p"); p.textContent = text; user.append(p); thread.append(user);
  const reply = document.createElement("article"); reply.className = "pg-msg";
  const heading = document.querySelector("#chat-messages .assistant-heading").cloneNode(true);
  heading.querySelector("span").textContent = document.querySelector("#model-select").value;
  const answer = document.createElement("p");
  const actions = document.querySelector("#chat-messages .message-actions").cloneNode(true);
  reply.append(heading, answer, actions); thread.append(reply);
  return answer;
}
document.querySelectorAll(".pg-composer").forEach(form => form.addEventListener("submit", event => {
  event.preventDefault();
  const input = form.querySelector("textarea"); const text = input.value.trim(); if (!text) return;
  const agent = mode === "Agente";
  if (agent) {
    document.querySelector(".agent .pg-msg--user p").textContent = text;
    resetPermission(); navigate("agente");
    startRun({ mode: "agent", conversationId: activeRoute, text, target: document.querySelector(".agent .pg-msg:not(.pg-msg--user) p") });
  } else {
    const destination = routes[activeRoute].view === "conversa" ? activeRoute : "conversa";
    renderConversation(destination); const answer = addMessage(text); navigate(destination);
    startRun({ mode: "chat", conversationId: destination, text, target: answer });
  }
  input.value = ""; updateForms();
  if (attachment) toast("O arquivo é exibido apenas como anexo visual nesta prévia.");
  requestAnimationFrame(() => { const area = document.querySelector("#scroll-area"); area.scrollTop = area.scrollHeight; });
}));
function openSettings(section = "conta") {
  const focused = document.activeElement;
  const menu = focused.closest(".composer-menu");
  settingsOpener = menu ? menuInvokers.get(menu.id) || focused : focused;
  closeComposerMenus(); closeNavigation();
  if (settingsOpener.getClientRects().length) settingsOpener.focus();
  settingsSearch.value = ""; filterSettings(); showSettings(section);
  dialog.showModal();
}
document.querySelectorAll("[data-settings], [data-model]").forEach(el => el.addEventListener("click", () => {
  openSettings(el.dataset.settings || (el.hasAttribute("data-model") ? "ambiente" : "conta"));
  if (el.hasAttribute("data-model")) document.querySelector("#model-select").focus();
}));
document.querySelectorAll("[data-close]").forEach(el => el.addEventListener("click", () => dialog.close()));
dialog.addEventListener("click", event => { if (event.target === dialog) { const rect = dialog.getBoundingClientRect(); if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) dialog.close(); } });
function syncEnvironment() {
  const model = document.querySelector("#model-select").value;
  const engineSelect = document.querySelector("#engine-select");
  const engine = engineSelect.value;
  document.querySelectorAll(".engine-name").forEach(el => { el.textContent = engine; });
  document.querySelectorAll('[popovertarget="engine-menu"]').forEach(trigger => trigger.setAttribute("aria-label", "Escolher motor: " + engine));
  document.querySelectorAll("[data-engine-option]").forEach(option => {
    const source = [...engineSelect.options].find(item => item.value === option.dataset.engineOption);
    option.setAttribute("aria-checked", String(Boolean(source && source.selected)));
    option.setAttribute("aria-disabled", String(!source || source.disabled));
  });
  document.querySelectorAll(".model-name").forEach(el => { el.textContent = model; });
  document.querySelectorAll('[popovertarget="model-menu"]').forEach(trigger => trigger.setAttribute("aria-label", "Escolher modelo: " + model));
  document.querySelectorAll("[data-model-option]").forEach(option => option.setAttribute("aria-checked", String(option.dataset.modelOption === model)));
  document.querySelector(".agent-heading .pg-badge").textContent = "Agente · " + engine;
  document.querySelector(".agent .assistant-heading span").textContent = model;
  document.querySelector(".permission-heading .pg-ask__who").textContent = engine + " · " + model + " · no projeto IA_SH_2";
}
document.querySelector("#model-select").addEventListener("change", syncEnvironment);
document.querySelector("#engine-select").addEventListener("change", syncEnvironment);
document.querySelector("#project-info").addEventListener("click", event => expandProject(event.currentTarget.getAttribute("aria-expanded") !== "true"));
document.querySelector("#collapse-nav").addEventListener("click", () => {
  if (matchMedia("(max-width: 760px)").matches) { closeNavigation(); document.querySelector("#open-nav").focus(); }
  else { app.classList.add("nav-collapsed"); document.querySelector("#open-nav").focus(); }
});
document.querySelector("#open-nav").addEventListener("click", () => {
  if (matchMedia("(max-width: 760px)").matches) {
    app.classList.add("nav-open"); document.querySelector("#nav-scrim").hidden = false;
    document.querySelector("#open-nav").setAttribute("aria-expanded", "true");
    document.querySelector("#collapse-nav").focus();
  } else { app.classList.remove("nav-collapsed"); document.querySelector("#collapse-nav").focus(); }
});
document.querySelector("#nav-scrim").addEventListener("click", closeNavigation);
document.addEventListener("keydown", event => {
  if (event.key === "Escape") closeNavigation();
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault(); if (dialog.open) dialog.close(); document.querySelector("[data-new]").click();
  }
  if (event.key === "Tab" && app.classList.contains("nav-open")) {
    const items = [...document.querySelectorAll("#sidebar a, #sidebar button, #sidebar summary")].filter(el => el.getClientRects().length && !el.disabled);
    const first = items[0]; const last = items.at(-1);
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
    if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
  }
});
function resetPermission() {
  document.querySelector("#permission-actions").hidden = false;
  const state = document.querySelector("#permission-state");
  state.dataset.state = "waiting";
  state.querySelector("span").textContent = "Aguardando você";
  state.querySelector("use").setAttribute("href", "#i-clock");
  document.querySelector(".permission-options").open = false;
  document.querySelector("#permission-result").hidden = true;
}
document.querySelectorAll("[data-permission]").forEach(el => el.addEventListener("click", () => {
  const denied = el.dataset.permission === "deny";
  document.querySelector("#permission-actions").hidden = true;
  const state = document.querySelector("#permission-state");
  state.dataset.state = denied ? "denied" : "complete";
  state.querySelector("span").textContent = denied ? "Negado" : "Autorizado";
  state.querySelector("use").setAttribute("href", denied ? "#i-close" : "#i-check");
  const result = document.querySelector("#permission-result"); result.hidden = false;
  result.textContent = denied ? "Pedido negado nesta demonstração. Nenhum comando foi executado." : el.dataset.permission === "session" ? "Regra demonstrativa: este comando, neste projeto, com o motor selecionado, até fechar a aba. Nenhum comando foi executado nem autorização persistida." : "Permissão única registrada nesta demonstração. Nenhum comando foi executado.";
  const reset = document.createElement("button"); reset.type = "button"; reset.className = "pg-btn"; reset.textContent = denied ? "Rever pedido" : "Revogar e rever pedido"; reset.addEventListener("click", () => { resetPermission(); document.querySelector('[data-permission="once"]').focus(); });
  result.append(" ", reset);
  reset.focus();
}));
const selectedMemories = () => [...document.querySelectorAll("[data-memory][aria-pressed='true']")].map(el => el.dataset.memory);
document.querySelectorAll("[data-memory]").forEach(el => el.addEventListener("click", () => {
  const active = el.getAttribute("aria-pressed") !== "true";
  el.setAttribute("aria-pressed", String(active)); el.querySelector(".memory-state").textContent = active ? "Selecionado" : "Desligado";
  const selected = selectedMemories();
  document.querySelector("#memory-summary").textContent = selected.length ? "Selecionado para esta sessão: " + selected.join(", ") + "." : "Nenhuma parte da memória está selecionada.";
  document.querySelector("#memory-confirm").disabled = !selected.length;
}));
document.querySelector("#memory-confirm").addEventListener("click", () => { navigate("inicio"); toast("Seleção ilustrativa: " + selectedMemories().join(", ") + "."); });
document.addEventListener("click", async event => {
  const button = event.target.closest("[data-copy]");
  if (!button) return;
  try { await navigator.clipboard.writeText([...button.closest(".pg-msg").querySelectorAll("p")].map(p => p.textContent).join("\n\n")); toast("Resposta copiada."); }
  catch { toast("Não foi possível copiar. Selecione o texto para copiar."); }
});
document.querySelectorAll("[data-attach]").forEach(el => el.addEventListener("click", () => { closeComposerMenus(); document.querySelector("#file-input").click(); }));
function renderAttachment() {
  document.querySelectorAll(".attachment-label").forEach(el => {
    el.replaceChildren(); el.hidden = !attachment; if (!attachment) return;
    const name = document.createElement("span"); name.textContent = attachment.name + " · anexo de demonstração";
    const remove = document.createElement("button"); remove.type = "button"; remove.textContent = "Remover"; remove.addEventListener("click", () => { attachment = null; document.querySelector("#file-input").value = ""; renderAttachment(); });
    el.append(name, remove);
  });
}
document.querySelector("#file-input").addEventListener("change", event => { attachment = event.target.files[0] || null; renderAttachment(); });
updateForms();
