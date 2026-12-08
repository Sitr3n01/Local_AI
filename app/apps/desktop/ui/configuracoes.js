"use strict";
const settingsSearch = document.querySelector("#settings-search");
const settingsTabs = [...document.querySelectorAll("[data-settings-tab]")];
const settingsPanels = [...document.querySelectorAll("[data-settings-panel]")];
let currentNickname = "Usuário";
let settingsOpener = null;

function showSettings(section = "conta") {
  const active = settingsTabs.find(tab => tab.dataset.settingsTab === section) || settingsTabs[0];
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
  settingsTabs.forEach(tab => { tab.hidden = !normalizeSettingsText(tab.textContent + " " + tab.dataset.settingsSearch).includes(query); });
  document.querySelectorAll("[data-settings-group]").forEach(group => {
    group.hidden = [...group.querySelectorAll("[data-settings-tab]")].every(tab => tab.hidden);
  });
  document.querySelector("#settings-search-empty").hidden = settingsTabs.some(tab => !tab.hidden);
}
settingsTabs.forEach(tab => tab.addEventListener("click", () => showSettings(tab.dataset.settingsTab)));
document.querySelectorAll("[data-settings-jump]").forEach(button => button.addEventListener("click", () => showSettings(button.dataset.settingsJump)));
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

const profileNickname = document.querySelector("#profile-nickname");
const profileStatus = document.querySelector("#profile-save-status");
/* Conta tem só o apelido: o nome que identifica este espaço (barra lateral e menu do usuário). O que
   os modelos sabem de você fica em Personalização → Sobre você, liberado pela memória. */
function renderProfile() {
  document.querySelectorAll("[data-profile-nickname]").forEach(element => { element.textContent = currentNickname; });
  document.querySelectorAll("[data-profile-avatar]").forEach(element => {
    element.textContent = currentNickname.charAt(0).toLocaleUpperCase("pt-BR") || "U";
  });
}
function validateNickname() {
  const valid = Boolean(profileNickname.value.trim());
  profileNickname.setAttribute("aria-invalid", String(!valid));
  document.querySelector("#profile-nickname-error").hidden = valid;
  return valid;
}
function updateProfileDraft() {
  const dirty = profileNickname.value !== currentNickname;
  document.querySelector("#profile-save").disabled = !dirty;
  document.querySelector("#profile-cancel").hidden = !dirty;
  profileStatus.textContent = dirty ? "Alterações não salvas." : "";
}
profileNickname.addEventListener("input", () => {
  if (profileNickname.getAttribute("aria-invalid") === "true") validateNickname();
  updateProfileDraft();
});
profileNickname.addEventListener("blur", validateNickname);

document.querySelector("#profile-cancel").addEventListener("click", () => {
  profileNickname.value = currentNickname;
  validateNickname(); updateProfileDraft();
  profileStatus.textContent = "Alterações descartadas.";
  profileNickname.focus();
});
document.querySelector("#profile-form").addEventListener("submit", event => {
  event.preventDefault();
  if (!validateNickname()) { profileNickname.focus(); return; }
  profileNickname.value = profileNickname.value.trim();
  currentNickname = profileNickname.value;
  renderProfile(); updateProfileDraft();
  // no app, quem confirma é o backend (ligacao.js); a prévia guarda só nesta aba
  profileStatus.textContent = Api.inTauri ? "Salvando…" : "Alterações salvas nesta aba.";
});
updateProfileDraft();

document.querySelector("#reduce-motion").addEventListener("change", event => { app.dataset.reduceMotion = String(event.target.checked); });

const requestedSettings = new URLSearchParams(location.search).get("configuracoes");
if (requestedSettings) openSettings(requestedSettings);
