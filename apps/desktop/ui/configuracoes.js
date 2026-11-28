"use strict";
const settingsSearch = document.querySelector("#settings-search");
const settingsTabs = [...document.querySelectorAll("[data-settings-tab]")];
const settingsPanels = [...document.querySelectorAll("[data-settings-panel]")];
let profileAvatarUrl = null;
let currentNickname = "Usuário";
let pendingAvatarUrl = null;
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
  if (settingsOpener && !settingsOpener.getClientRects().length && document.activeElement === document.body) document.querySelector("#open-nav").focus();
});

const profileNickname = document.querySelector("#profile-nickname");
const profileFullname = document.querySelector("#profile-fullname");
let currentFullname = profileFullname.value;
const profileStatus = document.querySelector("#profile-save-status");
function renderAvatar(element, url, nickname) {
  element.replaceChildren();
  if (url) {
    const photo = document.createElement("img"); photo.src = url; photo.alt = ""; element.append(photo);
  } else element.textContent = nickname.charAt(0).toLocaleUpperCase("pt-BR") || "S";
}
function renderProfile() {
  document.querySelectorAll("[data-profile-nickname]").forEach(element => { element.textContent = currentNickname; });
  document.querySelector("#profile-settings").setAttribute("aria-label", currentNickname + " — abrir configurações");
  document.querySelectorAll("[data-profile-avatar]").forEach(element => {
    renderAvatar(element, profileAvatarUrl, currentNickname);
  });
}
function validateNickname() {
  const valid = Boolean(profileNickname.value.trim());
  profileNickname.setAttribute("aria-invalid", String(!valid));
  document.querySelector("#profile-nickname-error").hidden = valid;
  return valid;
}
function updateProfileDraft() {
  const nickname = profileNickname.value.trim();
  const dirty = profileNickname.value !== currentNickname || profileFullname.value !== currentFullname || pendingAvatarUrl !== null;
  document.querySelector("#profile-save").disabled = !dirty;
  document.querySelector("#profile-cancel").hidden = !dirty;
  profileStatus.textContent = dirty ? "Alterações não salvas." : "";
  document.querySelector("#profile-nickname-preview").textContent = nickname || "Seu apelido";
  document.querySelectorAll("[data-profile-preview-avatar]").forEach(element => renderAvatar(element, pendingAvatarUrl || profileAvatarUrl, nickname));
}
profileNickname.addEventListener("input", () => {
  if (profileNickname.getAttribute("aria-invalid") === "true") validateNickname();
  updateProfileDraft();
});
profileNickname.addEventListener("blur", validateNickname);
profileFullname.addEventListener("input", updateProfileDraft);

document.querySelector("#profile-cancel").addEventListener("click", () => {
  if (pendingAvatarUrl) URL.revokeObjectURL(pendingAvatarUrl);
  pendingAvatarUrl = null;
  profileNickname.value = currentNickname; profileFullname.value = currentFullname;
  document.querySelector("#avatar-input").value = "";
  document.querySelector("#avatar-error").hidden = true;
  validateNickname(); updateProfileDraft();
  profileStatus.textContent = "Alterações descartadas.";
  profileNickname.focus();
});
document.querySelector("#profile-form").addEventListener("submit", event => {
  event.preventDefault();
  if (!validateNickname()) { profileNickname.focus(); return; }
  profileNickname.value = profileNickname.value.trim();
  currentNickname = profileNickname.value;
  profileFullname.value = profileFullname.value.trim(); currentFullname = profileFullname.value;
  if (pendingAvatarUrl) {
    if (profileAvatarUrl) URL.revokeObjectURL(profileAvatarUrl);
    profileAvatarUrl = pendingAvatarUrl; pendingAvatarUrl = null;
  }
  renderProfile(); updateProfileDraft();
  document.querySelector("#avatar-input").value = "";
  profileStatus.textContent = "Alterações salvas nesta aba.";
});
document.querySelector("#change-avatar").addEventListener("click", () => document.querySelector("#avatar-input").click());
document.querySelector("#avatar-input").addEventListener("change", event => {
  const file = event.target.files[0];
  if (!file) return;
  const error = document.querySelector("#avatar-error");
  if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) { error.hidden = false; error.textContent = "Escolha uma imagem PNG, JPEG ou WebP."; event.target.value = ""; return; }
  error.hidden = true;
  if (pendingAvatarUrl) URL.revokeObjectURL(pendingAvatarUrl);
  pendingAvatarUrl = URL.createObjectURL(file);
  updateProfileDraft();
});
window.addEventListener("pagehide", () => {
  if (profileAvatarUrl) URL.revokeObjectURL(profileAvatarUrl);
  if (pendingAvatarUrl) URL.revokeObjectURL(pendingAvatarUrl);
});
updateProfileDraft();

document.querySelector("#reduce-motion").addEventListener("change", event => { app.dataset.reduceMotion = String(event.target.checked); });
document.querySelector("#engine-select").addEventListener("change", event => { document.querySelector("#settings-engine-name").textContent = event.target.value; });
document.querySelector("#open-memory-settings").addEventListener("click", () => { dialog.close(); navigate("memoria"); });

const requestedSettings = new URLSearchParams(location.search).get("configuracoes");
if (requestedSettings) openSettings(requestedSettings);
