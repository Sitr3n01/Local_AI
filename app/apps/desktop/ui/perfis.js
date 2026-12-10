"use strict";
/*
 * Perfis por modelo: contexto adaptável, esforço e amostragem por modo.
 * Carregado antes de ligacao.js; usa selectedModel(), inAgentMode(), allModels e savedSettings dele
 * só em tempo de execução. O formato vem de docs/CONTRATO-PERFIS.md.
 */
const effortLabels = { low: "Baixo", medium: "Médio", high: "Alto", xhigh: "Muito alto", max: "Máximo" };
const effortHints = { low: "Para perguntas mais diretas.", medium: "Equilíbrio entre rapidez e profundidade.", high: "Para explorar questões mais complexas.", xhigh: "Raciocínio longo para problemas difíceis.", max: "O máximo de raciocínio do modelo." };
const experimentalWarning = "Lento; pode perder detalhes.";
const samplingKeys = ["temperature", "topP", "topK", "minP", "presencePenalty", "repeatPenalty", "maxTokens"];
const prefsByModel = new Map();   // id do modelo -> { chat, agent }
const prefsLoading = new Set();
let profileEditorMode = "chat";

const modeKey = () => (inAgentMode() ? "agent" : "chat");
const experimentalOn = () => document.querySelector("#experimental-effort").checked;
const profileModels = () => (typeof allModels === "undefined" ? [] : allModels).filter(model => model.profile);
const tierLabel = (profile, name) => ((profile.tiers.find(tier => tier.name === name) || {}).label) || tierDisplay(name);

/* Rótulo de um degrau fora do perfil (um evento, uma recusa): "1024k" vira "1M"; 512k fica como está. */
function tierDisplay(name) {
  const match = /^(\d+)k$/.exec(String(name || ""));
  const size = match ? Number(match[1]) : 0;
  return size >= 1024 && size % 1024 === 0 ? size / 1024 + "M" : name;
}

/* O degrau que vale para o modelo no modo atual: o escolhido ou, no automático, o teto. */
function activeTier(model) {
  const { profile } = model;
  const mine = (prefsByModel.get(model.id) || {})[modeKey()] || {};
  const named = name => profile.tiers.find(tier => tier.name === name);
  return (mine.context && mine.context !== "auto" && named(mine.context)) || named(profile.autoCeiling) || profile.tiers[0] || null;
}

function ensurePrefs(model) {
  if (prefsByModel.has(model.id)) return prefsByModel.get(model.id);
  if (!prefsLoading.has(model.id)) {
    prefsLoading.add(model.id);
    Api.modelPrefsGet(model.id).then(prefs => { prefsByModel.set(model.id, prefs); }).catch(() => {})
      .finally(() => { prefsLoading.delete(model.id); syncEnvironment(); document.dispatchEvent(new CustomEvent("ia:prefs", { detail: { saved: false } })); });
  }
  return null;
}
function warn(warnings) { if (warnings && warnings.length) toast(warnings.join(" ")); }

/* Salva um campo do modo atual (menu do compositor). */
function savePref(model, key, patch) {
  const current = (prefsByModel.get(model.id) || {})[key] || {};
  return Api.modelPrefsSave(model.id, key, { ...current, ...patch }).then(result => {
    prefsByModel.set(model.id, result.prefs); warn(result.warnings); syncEnvironment();
    document.dispatchEvent(new CustomEvent("ia:prefs", { detail: { saved: true } }));
  }).catch(failure);
}

function menuOption({ label, hint, checked, disabled, tag, warning, onPick }) {
  const button = document.createElement("button");
  button.type = "button"; button.className = "composer-menu__option"; button.setAttribute("role", "menuitemradio");
  button.setAttribute("aria-checked", String(Boolean(checked))); button.tabIndex = -1;
  const text = document.createElement("span"); text.append(label);
  if (tag) { const chip = document.createElement("span"); chip.className = "option-tag"; chip.textContent = tag; text.append(" ", chip); }
  if (hint) { const small = document.createElement("small"); small.textContent = hint; text.append(small); }
  if (warning) {
    const small = document.createElement("small"); small.className = "option-warning"; small.textContent = warning; text.append(small);
    button.title = warning;
  }
  const check = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  check.setAttribute("class", "pg-icon"); check.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use"); use.setAttribute("href", "#i-check"); check.append(use);
  button.append(text, check);
  if (disabled) button.setAttribute("aria-disabled", "true");
  button.addEventListener("click", event => {
    if (disabled) { event.preventDefault(); return; }
    onPick();
  });
  return button;
}
function noteLine(text) {
  const line = document.createElement("button");
  line.type = "button"; line.className = "composer-menu__option"; line.setAttribute("role", "menuitem");
  line.setAttribute("aria-disabled", "true"); line.tabIndex = -1;
  const label = document.createElement("span"); label.textContent = text; line.append(label);
  return line;
}

/* ---- Menu do modelo: Contexto e Esforço ---- */
function renderContextMenu(model, prefs, key) {
  const { profile } = model;
  const list = document.querySelector("#context-options");
  const trigger = document.querySelector("#model-context");
  const chosen = (prefs && prefs[key] && prefs[key].context) || "auto";
  if (profile.fixed) {
    const only = profile.tiers[0];
    const text = only ? only.label : "fixo";
    document.querySelector("#context-name").textContent = text;
    trigger.setAttribute("aria-label", "Contexto: " + text);
    list.replaceChildren(menuOption({ label: "Janela fixa de " + text, hint: "Este modelo não muda de contexto.", checked: true, disabled: true, onPick() {} }));
    return;
  }
  const items = [menuOption({
    label: "Automático (até " + tierLabel(profile, profile.autoCeiling) + ")", checked: chosen === "auto",
    onPick: () => { savePref(model, key, { context: "auto" }); closeComposerMenu("#context-menu", "#model-context"); }
  })];
  profile.tiers.forEach(tier => {
    const blocked = !tier.admissible && !tier.experimental;
    items.push(menuOption({
      label: tier.label, checked: chosen === tier.name, disabled: blocked,
      hint: blocked ? "só no modo dedicado" : null, tag: tier.experimental ? "experimental" : null,
      warning: tier.experimental ? experimentalWarning : null,
      onPick: () => { savePref(model, key, { context: tier.name }); closeComposerMenu("#context-menu", "#model-context"); }
    }));
  });
  list.replaceChildren(...items);
  const text = chosen === "auto" ? "Automático" : tierLabel(profile, chosen);
  document.querySelector("#context-name").textContent = text;
  trigger.setAttribute("aria-label", "Contexto: " + text);
}

function effortChoices(card) {
  const levels = card.effort.selectable.map(id => ({ id, experimental: false }));
  if (experimentalOn()) card.effort.experimental.forEach(id => levels.push({ id, experimental: true }));
  return levels;
}
function renderEffortMenu(model, prefs, key) {
  const { profile } = model;
  const card = profile.modes[key];
  const list = document.querySelector("#effort-options");
  const trigger = document.querySelector("#model-effort");
  const setValue = text => {
    document.querySelector("#effort-name").textContent = text;
    trigger.setAttribute("aria-label", "Esforço: " + text);
  };
  if (!profile.reasoningQualified || !card) {
    setValue("Indisponível");
    list.replaceChildren(noteLine(card ? "Raciocínio indisponível neste modelo" : "Indisponível neste modo"));
    return;
  }
  const mine = (prefs && prefs[key]) || {};
  const on = (mine.thinking || card.thinking) === "on";
  // com o raciocínio desligado o esforço não vai ao servidor: nenhum nível vale
  const current = on ? mine.effort || card.effort.default : null;
  const items = effortChoices(card).map(level => menuOption({
    label: effortLabels[level.id] || level.id, checked: current === level.id,
    hint: level.id === card.effort.default ? "Padrão" : effortHints[level.id] || null,
    tag: level.experimental ? "experimental" : null, warning: level.experimental ? experimentalWarning : null,
    // escolher um nível com o raciocínio desligado o liga de novo
    onPick: () => { savePref(model, key, on ? { effort: level.id } : { effort: level.id, thinking: "on" }); closeComposerMenu("#effort-menu", "#model-effort"); }
  }));
  if (profile.thinkingToggle) {
    const toggle = menuOption({
      label: "Raciocínio: " + (on ? "ligado" : "desligado"), checked: false,
      hint: on ? "Clique para desligar." : "Clique para ligar.",
      onPick: () => { savePref(model, key, { thinking: on ? "off" : "on" }); closeComposerMenu("#effort-menu", "#model-effort"); }
    });
    toggle.setAttribute("role", "menuitem"); toggle.classList.add("composer-menu__group-start");
    items.push(toggle);
  }
  list.replaceChildren(...items);
  setValue(current === null ? "Desligado" : effortLabels[current] || current);
}

function refreshComposerMenus() {
  const model = typeof selectedModel === "function" ? selectedModel() : null;
  const hasProfile = Boolean(model && model.profile);
  document.querySelector("#model-context").hidden = !hasProfile;
  document.querySelector("#model-effort").hidden = !hasProfile;
  if (!hasProfile) return;
  const key = modeKey();
  const prefs = ensurePrefs(model);
  renderContextMenu(model, prefs, key);
  renderEffortMenu(model, prefs, key);
}

/* ---- Configurações: Ajustes por modelo ---- */
const pf = id => document.querySelector("#pf-" + id);
function editorModel() { return profileModels().find(model => model.id === pf("model").value) || null; }
function option(value, text) { return new Option(text, value); }

function fillEditor() {
  const model = editorModel();
  if (!model) return;
  const card = model.profile.modes[profileEditorMode];
  const prefs = ((prefsByModel.get(model.id) || {})[profileEditorMode]) || {};
  document.querySelectorAll("[data-pf-mode]").forEach(button => {
    const available = Boolean(model.profile.modes[button.dataset.pfMode]);
    button.hidden = !available;
    button.setAttribute("aria-pressed", String(button.dataset.pfMode === profileEditorMode));
  });
  const fields = document.querySelectorAll("#profile-section .pf-grid select, #profile-section .pf-grid input, #pf-save, #pf-reset");
  fields.forEach(el => { el.disabled = !card; });
  if (!card) return;
  const { profile } = model;
  const context = pf("context");
  context.replaceChildren(option("", "Padrão (automático)"), option("auto", "Automático (até " + tierLabel(profile, profile.autoCeiling) + ")"),
    ...profile.tiers.map(tier => {
      const blocked = !tier.admissible && !tier.experimental;
      const item = option(tier.name, tier.label + (tier.experimental ? " (experimental, lento)" : "") + (blocked ? " (só no modo dedicado)" : ""));
      item.disabled = blocked; return item;
    }));
  if (profile.fixed) { context.replaceChildren(option("", "Janela fixa")); context.disabled = true; }
  context.value = prefs.context || "";
  const thinking = pf("thinking");
  thinking.disabled = !profile.thinkingToggle; thinking.value = prefs.thinking || "";
  const effortSelect = pf("effort");
  if (profile.reasoningQualified) {
    effortSelect.replaceChildren(option("", "Padrão (" + (effortLabels[card.effort.default] || card.effort.default) + ")"),
      ...effortChoices(card).map(level => option(level.id, (effortLabels[level.id] || level.id) + (level.experimental ? " (experimental, lento)" : ""))));
    effortSelect.value = prefs.effort || "";
  } else {
    effortSelect.replaceChildren(option("", "Indisponível neste modelo")); effortSelect.disabled = true;
  }
  samplingKeys.forEach(name => {
    const input = pf(name);
    input.value = prefs[name] == null ? "" : String(prefs[name]);
    input.placeholder = card[name === "maxTokens" ? "maxTokens" : "sampling"] == null ? "padrão"
      : "padrão: " + (name === "maxTokens" ? card.maxTokens : card.sampling[name]);
    input.removeAttribute("aria-invalid");
  });
}
function renderEditor() {
  const section = document.querySelector("#profile-section");
  const models = profileModels();
  section.hidden = !models.length;
  if (!models.length) return;
  const select = pf("model");
  const before = select.value;
  select.replaceChildren(...models.map(model => option(model.id, model.name)));
  const selected = typeof selectedModel === "function" ? selectedModel() : null;
  select.value = models.some(model => model.id === before) ? before : (selected && selected.profile ? selected.id : models[0].id);
  const model = editorModel();
  if (!model.profile.modes[profileEditorMode]) profileEditorMode = model.profile.modes.chat ? "chat" : "agent";
  ensurePrefs(model);
  fillEditor();
}
function collectPrefs() {
  const prefs = { context: pf("context").value || null, thinking: pf("thinking").value || null, effort: pf("effort").value || null };
  samplingKeys.forEach(name => { const raw = pf(name).value.trim(); prefs[name] = raw === "" ? null : Number(raw); });
  return prefs;
}
function showEditorResult(sent, result) {
  prefsByModel.set(editorModel().id, result.prefs);
  fillEditor(); refreshComposerMenus();
  document.dispatchEvent(new CustomEvent("ia:prefs", { detail: { saved: true } }));
  const got = result.prefs[profileEditorMode] || {};
  samplingKeys.forEach(name => { if (sent[name] != null && got[name] == null) pf(name).setAttribute("aria-invalid", "true"); });
  pf("status").textContent = result.warnings && result.warnings.length ? result.warnings.join(" ") : "Salvo.";
}
document.querySelector("#pf-model").addEventListener("change", () => { pf("status").textContent = ""; renderEditor(); });
document.querySelectorAll("[data-pf-mode]").forEach(button => button.addEventListener("click", () => {
  profileEditorMode = button.dataset.pfMode; pf("status").textContent = ""; fillEditor();
}));
document.querySelector("#pf-save").addEventListener("click", () => {
  const model = editorModel(); if (!model) return;
  const sent = collectPrefs();
  Api.modelPrefsSave(model.id, profileEditorMode, sent).then(result => showEditorResult(sent, result)).catch(failure);
});
document.querySelector("#pf-reset").addEventListener("click", () => {
  const model = editorModel(); if (!model) return;
  Api.modelPrefsReset(model.id, profileEditorMode).then(result => {
    showEditorResult({}, result); if (!(result.warnings || []).length) pf("status").textContent = "Padrões restaurados.";
  }).catch(failure);
});
document.querySelector("#model-select").addEventListener("change", () => { refreshComposerMenus(); renderEditor(); });
document.querySelector("#experimental-effort").addEventListener("change", () => { refreshComposerMenus(); fillEditor(); });

/* Qualquer troca de modelo, modo ou lista passa por syncEnvironment (painel.js). */
const baseSyncEnvironment = syncEnvironment;
syncEnvironment = function () { baseSyncEnvironment(); refreshComposerMenus(); renderEditor(); };

/* ---- Aviso "Ampliando o contexto" ---- */
let growingTier = null;   // vindo do evento de contexto do chat
let reloadingTier = null; // vindo do estado dos modos
function showGrowing() {
  const tier = reloadingTier || growingTier;
  const pill = document.querySelector("#context-pill");
  pill.hidden = !tier;
  document.querySelector("#context-pill-text").textContent = tier ? "Ampliando o contexto para " + tier + "…" : "";
}
function noteContextEvent(event) {
  growingTier = event.event === "grow" || event.event === "retry-grow" ? tierDisplay(event.tier) : null;
  showGrowing();
}
function clearContextGrowing() { if (growingTier) { growingTier = null; showGrowing(); } }
function noteReloading(reloading) {
  const next = reloading ? tierDisplay(reloading.tier) : null;
  if (next === reloadingTier) return;
  reloadingTier = next; showGrowing();
}
