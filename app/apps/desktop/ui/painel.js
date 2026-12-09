"use strict";
const app = document.querySelector("#app");
const dialog = document.querySelector("#settings-dialog");
/* As conversas entram em `routes` como "c-<id>" (conversas.js); aqui ficam só as telas fixas. */
const routes = {
  inicio: { view: "inicio", title: "Nova conversa", context: "Espaço pessoal" },
  servidor: { view: "servidor", title: "Painel do servidor", context: "Espaço pessoal" }
};
let activeRoute = "inicio";
let focusHomeOnShow = false;
const conversationDrafts = new Map();
const thread = document.querySelector("#chat-messages");
const agentStack = document.querySelector(".activity-stack");
const threadCache = new Map(); // rota -> nós das mensagens (guardados enquanto a conversa não está na tela)
let mountedRoute = null;       // rota cujas mensagens estão nos contêineres agora
let conversationLoader = () => {}; // conversas.js troca por quem lê o histórico guardado
const homeInput = document.querySelector("#home-input");
const threadInput = document.querySelector("#thread-input");
let mode = "Chat";
let effort = "medium";
let toastTimer;
const menuInvokers = new Map();
function toast(message) {
  const el = document.querySelector("#toast");
  el.textContent = message; el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 4200);
}
/** Movimento liberado: nem o app nem o sistema pedem redução. */
function motionAllowed() {
  return app.dataset.reduceMotion !== "true" && !matchMedia("(prefers-reduced-motion: reduce)").matches;
}
/** A transição mais recente: só ela tira a marca `data-vt` ao terminar. */
let transitionToken = 0;
let runningTransition = null;
/** Uma escolha explícita de modo vence a navegação cuja animação ainda não aplicou a tela. */
function cancelVisualTransition() {
  ++transitionToken;
  runningTransition?.skipTransition();
  runningTransition = null;
  delete document.documentElement.dataset.vt;
}
/**
 * Anima a navegação quando o movimento está liberado e a janela está à vista.
 * O tema aplica direto. Na troca de tela, o compositor desliza e o conteúdo esmaece.
 */
function withTransition(kind, update) {
  const root = document.documentElement;
  // O tema é aplicado diretamente: uma captura da janela não pode engolir o próximo clique.
  if (kind === "theme") { update(); return; }
  cancelVisualTransition();
  if (!document.startViewTransition || !motionAllowed() || document.visibilityState !== "visible") { update(); return; }
  const token = transitionToken;
  root.dataset.vt = kind;
  const transition = document.startViewTransition(() => { if (token === transitionToken) update(); });
  runningTransition = transition;
  // trocar de tela de novo antes do fim pula esta transição: não é erro
  transition.ready.catch(() => {});
  // só a última transição limpa a marca; a pulada não a tira da que está rodando
  transition.finished.finally(() => { if (token === transitionToken) { delete root.dataset.vt; runningTransition = null; } });
}
function closeNavigation() {
  app.classList.remove("nav-open");
  document.querySelector("#nav-scrim").hidden = true;
  if (matchMedia("(max-width: 760px)").matches) {
    document.dispatchEvent(new CustomEvent("ia:sidebar-request", { detail: { expanded: false } }));
  }
}
/* As mensagens do chat ficam em #chat-messages; as do agente, antes da pilha de atividade. */
function threadNodes(view) {
  return view === "agente" ? [...document.querySelectorAll(".agent > .pg-msg")] : [...thread.childNodes];
}
function clearThreads() {
  thread.replaceChildren();
  document.querySelectorAll(".agent > .pg-msg").forEach(node => node.remove());
}
function placeNodes(view, nodes) {
  if (view === "agente") agentStack.before(...nodes); else thread.append(...nodes);
}
/** Coloca na tela as mensagens da conversa `route` e guarda as da que estava antes. */
function mountThread(route) {
  if (mountedRoute === route) return;
  if (mountedRoute && routes[mountedRoute]) threadCache.set(mountedRoute, threadNodes(routes[mountedRoute].view));
  clearThreads();
  mountedRoute = route;
  placeNodes(routes[route].view, threadCache.get(route) || []);
  threadCache.delete(route);
}
/** Esquece a conversa (apagada): rota, mensagens guardadas e, se estiver na tela, o que ela mostra. */
function forgetThread(route) {
  threadCache.delete(route);
  conversationDrafts.delete(route);
  if (mountedRoute === route) { clearThreads(); mountedRoute = null; }
  delete routes[route];
}
function markCurrentRoute() {
  document.querySelectorAll("[data-chat-route]").forEach(link => {
    if (link.dataset.chatRoute === activeRoute) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  });
}
function show(route) {
  if (!Object.hasOwn(routes, route)) route = "inicio";
  if (route !== activeRoute) {
    if (routes[activeRoute] && ["conversa", "agente"].includes(routes[activeRoute].view)) conversationDrafts.set(activeRoute, threadInput.value);
    threadInput.value = conversationDrafts.get(route) || "";
  }
  activeRoute = route;
  const { view, title } = routes[route];
  app.dataset.view = view;
  document.querySelectorAll(".view").forEach(el => { el.hidden = el.dataset.view !== view; });
  document.querySelector("#page-title").textContent = title;
  markCurrentRoute();
  if (view === "conversa" || view === "agente") {
    mountThread(route);
    if (!routes[route].loaded) conversationLoader(route);
  }
  document.querySelector("#conversation-footer").hidden = !["agente", "conversa"].includes(view);
  if (view === "agente" || view === "conversa") setMode(view === "agente" ? "Agente" : "Chat");
  threadInput.placeholder = view === "agente" ? "Acrescente uma instrução para o agente" : "Continue a conversa";
  // o modo é o da conversa: só o início escolhe o modo
  document.querySelectorAll("#thread-mode").forEach(chip => {
    const locked = view === "conversa" || view === "agente";
    chip.disabled = locked;
    chip.title = locked ? "O modo é definido ao iniciar a conversa." : "";
  });
  closeNavigation();
  document.querySelector("#scroll-area").scrollTop = 0;
  updateForms();
  if (route === "inicio" && focusHomeOnShow) { focusHomeOnShow = false; homeInput.focus(); }
  // a tela já trocou: com a transição de visualização, isso acontece depois do hashchange
  document.dispatchEvent(new CustomEvent("ia:route", { detail: { route } }));
}
window.addEventListener("hashchange", () => withTransition("route", () => show(location.hash.slice(1))));
function navigate(view) { if (location.hash === "#" + view) show(view); else location.hash = view; }
show(location.hash.slice(1));
// a entrada do compositor (ahri-dock-enter) é só da primeira abertura; depois, as trocas de tela animam
setTimeout(() => app.classList.add("settled"), 1000);
function updateForms() {
  document.querySelectorAll(".pg-composer").forEach(form => {
    const attached = window.Attachments ? Attachments.count(form) : 0;
    form.querySelector('[type="submit"]').disabled = !form.querySelector("textarea").value.trim() && !attached;
  });
}
function setMode(value) {
  mode = value;
  document.querySelectorAll("[data-composer-mode]").forEach(trigger => {
    trigger.dataset.mode = value;
    trigger.querySelector(".mode-name").textContent = value;
    trigger.setAttribute("aria-label", "Escolher modo: " + value);
  });
  // o motor fica no menu de modelos nos dois modos; no chat, avisa que ele vale para o agente
  document.querySelector("#model-engine-hint").hidden = value === "Agente";
  // a pasta de trabalho e as permissões só valem para o agente (pasta.js)
  document.querySelectorAll("[data-workspace], [data-permission-chip]").forEach(chip => { chip.hidden = value !== "Agente"; });
  // fotos e vídeos só vão no chat (anexos.js)
  document.querySelectorAll("[data-attach]").forEach(button => { button.hidden = value === "Agente"; });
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
  const anchor = trigger.getBoundingClientRect();
  const bounds = menu.getBoundingClientRect();
  const below = anchor.bottom + 8;
  // Os seletores ficam embaixo da caixa de texto: abrindo para cima, o menu sobe acima dela (sem
  // cobri-la com o botão de enviar aparecendo ao lado). Sem espaço acima, fica junto do seletor.
  const dock = trigger.closest(".composer-controls") && trigger.closest(".ahri-composer").querySelector(".ahri-dock");
  const ceiling = dock && dock.getBoundingClientRect().top - bounds.height - 8 >= 16 ? dock.getBoundingClientRect().top : anchor.top;
  let top = below + bounds.height <= innerHeight - 16 ? below : Math.max(16, ceiling - bounds.height - 8);
  let left = menu.dataset.align === "end" ? anchor.right - bounds.width : anchor.left;
  if (["effort-menu", "context-menu", "engine-menu", "appearance-menu"].includes(menu.id)) {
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
    if (event.key === "Escape" || (["effort-menu", "context-menu", "engine-menu", "appearance-menu"].includes(menu.id) && event.key === "ArrowLeft")) {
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
  closeComposerMenu("#engine-menu", "#model-engine");
}));
document.querySelector("[data-engine-back]").addEventListener("click", () => closeComposerMenu("#engine-menu", "#model-engine"));

document.querySelectorAll("[data-model-option]").forEach(option => option.addEventListener("click", () => {
  document.querySelector("#model-select").value = option.dataset.modelOption;
  syncEnvironment(); closeComposerMenu("#model-menu");
}));
document.querySelector("[data-effort-back]").addEventListener("click", () => closeComposerMenu("#effort-menu", "#model-effort"));
document.querySelector("[data-context-back]").addEventListener("click", () => closeComposerMenu("#context-menu", "#model-context"));
function closeComposerMenus() {
  [...document.querySelectorAll(".composer-menu:popover-open")].reverse().forEach(menu => { if (menu.matches(":popover-open")) menu.hidePopover(); });
}

document.querySelectorAll("[data-account-route]").forEach(button => button.addEventListener("click", () => {
  closeComposerMenus();
  navigate(button.dataset.accountRoute);
  document.querySelector("#main").focus();
}));
// o submenu Aparência saiu do menu do usuário (29/11); o tema fica no botão da barra lateral e nas configurações
document.querySelectorAll("[data-theme-back]").forEach(el => el.addEventListener("click", () => closeComposerMenu("#appearance-menu")));
document.querySelector("#scroll-area").addEventListener("scroll", closeComposerMenus);
window.addEventListener("resize", closeComposerMenus);
/** A conversa reserva a calha da barra de rolagem dos dois lados (ahri.css); o compositor, que fica
 *  fora da rolagem, recua o mesmo tanto. A largura da calha depende do sistema, por isso é medida. */
function measureScrollGutter() {
  const area = document.querySelector("#scroll-area");
  const side = Math.max(0, (area.offsetWidth - area.clientWidth) / 2);
  document.documentElement.style.setProperty("--scroll-gutter", side + "px");
}
measureScrollGutter();
window.addEventListener("resize", measureScrollGutter);
// a conversa nova fica no modo de agora: é o seletor Chat | Agente do cabeçalho que o escolhe (superficie.js)
document.querySelectorAll("[data-new]").forEach(el => el.addEventListener("click", () => {
  homeInput.value = ""; focusHomeOnShow = true; navigate("inicio");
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
document.querySelectorAll(".pg-composer").forEach(form => form.addEventListener("submit", event => {
  event.preventDefault();
  const input = form.querySelector("textarea"); const text = input.value.trim();
  const attached = window.Attachments ? Attachments.count(form) : 0;
  if (!text && !attached) return;
  if (activeRun) { toast("Espere a resposta terminar ou toque em Parar."); return; }
  if (attached) {
    const reason = Attachments.blocked(form);
    if (reason) { toast(reason); return; }
    if (Attachments.busy(form)) { toast("Espere os anexos ficarem prontos."); return; }
  }
  // modo agente sem pasta (nem a do projeto, nem a padrão): pergunta antes e envia depois
  const agentMode = activeRoute === "inicio" ? mode === "Agente" : Boolean(routes[activeRoute] && routes[activeRoute].mode === "agent");
  if (agentMode && window.Workspace && !window.Workspace.current()) {
    window.Workspace.ask().then(path => { if (path) form.requestSubmit(); }).catch(failure);
    return;
  }
  const sent = sendFromComposer(text, attached ? Attachments.take(form) : []);
  if (!sent) return;
  input.value = ""; if (attached) Attachments.clear(form); updateForms();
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
  document.querySelectorAll('[popovertarget="engine-menu"]').forEach(trigger => trigger.setAttribute("aria-label", "Motor: " + engine));
  document.querySelectorAll("[data-engine-option]").forEach(option => {
    const source = [...engineSelect.options].find(item => item.value === option.dataset.engineOption);
    const off = !source || source.disabled;
    option.setAttribute("aria-checked", String(Boolean(source && source.selected)));
    option.setAttribute("aria-disabled", String(off));
    // só o motor que não dá para usar ganha uma linha de nota; os outros ficam só com o nome
    const note = option.querySelector("small");
    if (off && !note) { const small = document.createElement("small"); small.textContent = "Indisponível"; option.firstElementChild.append(small); }
    else if (!off && note) note.remove();
  });
  document.querySelectorAll(".model-name").forEach(el => { el.textContent = model; });
  document.querySelectorAll('[popovertarget="model-menu"]').forEach(trigger => trigger.setAttribute("aria-label", "Escolher modelo: " + model));
  document.querySelectorAll("[data-model-option]").forEach(option => option.setAttribute("aria-checked", String(option.dataset.modelOption === model)));
  // o + dos anexos depende de o modelo ler imagens (anexos.js)
  document.dispatchEvent(new CustomEvent("ia:model"));
}
document.querySelector("#model-select").addEventListener("change", syncEnvironment);
document.querySelector("#engine-select").addEventListener("change", syncEnvironment);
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
const selectedMemories = () => [...document.querySelectorAll("[data-memory][aria-pressed='true']")].map(el => el.dataset.memory);
document.querySelectorAll("[data-memory]").forEach(el => el.addEventListener("click", () => {
  const active = el.getAttribute("aria-pressed") !== "true";
  el.setAttribute("aria-pressed", String(active)); el.querySelector(".memory-state").textContent = active ? "Selecionado" : "Desligado";
  const selected = selectedMemories();
  document.querySelector("#memory-summary").textContent = selected.length ? "Selecionado para esta sessão: " + selected.join(", ") + "." : "Nenhuma parte da memória está selecionada.";
  document.querySelector("#memory-confirm").disabled = !selected.length;
}));
document.addEventListener("click", async event => {
  const button = event.target.closest("[data-copy]");
  if (!button) return;
  const message = button.closest(".pg-msg");
  const answer = message.querySelector(":scope > .message-answer");
  const refusal = message.querySelector(":scope > .refusal__text");
  const text = AgentAnswer.source(answer) + (refusal ? "\n\n" + refusal.textContent : "");
  try { await navigator.clipboard.writeText(text); toast("Resposta copiada."); }
  catch { toast("Não foi possível copiar. Selecione o texto para copiar."); }
});
updateForms();
