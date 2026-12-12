"use strict";
const settingsSearch = document.querySelector("#settings-search");
const settingsTabs = [...document.querySelectorAll("[data-settings-tab]")];
const settingsPanels = [...document.querySelectorAll("[data-settings-panel]")];
let currentNickname = "Usuário";
let settingsOpener = null;
/* Endereços antigos: Conta e Preferências deixaram de existir (a conta virou Personalização). */
const settingsAliases = { conta: "personalizacao", preferencias: "geral" };

function showSettings(section = "geral") {
  const wanted = settingsAliases[section] || section;
  const active = settingsTabs.find(tab => tab.dataset.settingsTab === wanted) || settingsTabs[0];
  settingsTabs.forEach(tab => {
    if (tab === active) tab.setAttribute("aria-current", "page");
    else tab.removeAttribute("aria-current");
  });
  settingsPanels.forEach(panel => { panel.hidden = panel.dataset.settingsPanel !== active.dataset.settingsTab; });
  document.querySelector("#settings-title").textContent = active.textContent.trim();
  document.querySelector("#settings-content").scrollTop = 0;
}

const normalizeSettingsText = text => text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
function filterSettings() {
  const query = normalizeSettingsText(settingsSearch.value.trim());
  // a busca casa no começo das palavras: "tema" acha Geral, e não o "sistema" do Chat
  settingsTabs.forEach(tab => { tab.hidden = !(" " + normalizeSettingsText(tab.textContent + " " + tab.dataset.settingsSearch)).includes(" " + query); });
  document.querySelector("#settings-search-empty").hidden = settingsTabs.some(tab => !tab.hidden);
}
settingsTabs.forEach(tab => tab.addEventListener("click", () => showSettings(tab.dataset.settingsTab)));
// um botão "ir para" qualquer página (data-settings-jump), também os criados depois
document.addEventListener("click", event => {
  const jump = event.target.closest("[data-settings-jump]");
  if (jump) showSettings(jump.dataset.settingsJump);
});
settingsSearch.addEventListener("input", filterSettings);
settingsSearch.addEventListener("keydown", event => {
  if (event.key === "Escape" && settingsSearch.value) {
    event.preventDefault(); event.stopPropagation(); settingsSearch.value = ""; filterSettings();
  }
});
dialog.addEventListener("close", () => {
  settingsSearch.value = ""; filterSettings();
  if (settingsOpener && settingsOpener.getClientRects().length) settingsOpener.focus();
  else if (document.activeElement === document.body) document.querySelector("#sidebar-toggle").focus();
});

/* O nome que identifica este espaço (barra lateral e menu do usuário); personalizacao.js o edita. */
function renderProfile() {
  document.querySelectorAll("[data-profile-nickname]").forEach(element => { element.textContent = currentNickname; });
  document.querySelectorAll("[data-profile-avatar]").forEach(element => {
    element.textContent = ([...currentNickname][0] || "").toLocaleUpperCase("pt-BR") || "U";
  });
}

/* Em Atalhos, "Enviar mensagem" acompanha a escolha de Conversas (e as configurações gravadas). */
function syncSendShortcut() {
  const ctrl = document.querySelector("#send-shortcut").value === "ctrl-enter";
  document.querySelector("#shortcut-send").textContent = ctrl ? "Ctrl + Enter" : "Enter";
}
document.querySelector("#send-shortcut").addEventListener("change", syncSendShortcut);
document.addEventListener("ia:settings", syncSendShortcut);
syncSendShortcut();

document.querySelector("#reduce-motion").addEventListener("change", event => { app.dataset.reduceMotion = String(event.target.checked); });

const requestedSettings = new URLSearchParams(location.search).get("configuracoes");
if (requestedSettings) openSettings(requestedSettings);
