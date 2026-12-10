"use strict";
/*
 * Personalização, nas configurações: um formulário só para quem você é e como quer as respostas.
 * - "Seu nome" vale nos dois lugares: o apelido das configurações (barra lateral) e o fato `nome`
 *   do perfil (o que os modelos leem). Salvar grava os dois, para nunca ficarem diferentes.
 * - "O que você faz?" e "Como você prefere as respostas?" são os fatos `trabalho` e `preferencias`;
 *   "Outros fatos" são os demais fatos do perfil.
 * - "Onde isso vale" diz para onde o texto vai: no chat, entra no começo de cada conversa (se
 *   "Usar no chat" estiver ligado); um agente só lê com a sua permissão, a cada pedido.
 * Carregado depois de memoria.js (MemoryKit) e de ligacao.js (saveSettings). Todo texto entra no
 * DOM por textContent.
 */
(() => {
  const { h, state, reload, setState, message } = window.MemoryKit;
  const form = document.querySelector("#personal-form");
  const nameInput = form.querySelector("#personal-name");
  const workInput = form.querySelector("#personal-work");
  const styleInput = form.querySelector("#personal-style");
  const factsList = form.querySelector("#personal-facts");
  const saveButton = form.querySelector("#personal-save");
  const resetButton = form.querySelector("#personal-reset");
  const status = form.querySelector("#personal-status");
  const error = form.querySelector("#personal-error");
  const profileState = document.querySelector('[data-mem-state="profile"]');
  const size = document.querySelector("#personal-size");
  const chatSwitch = document.querySelector("#personalize-chat");

  /** Os fatos do perfil que têm campo próprio; os demais são "Outros fatos". */
  const FIXED_KEYS = ["nome", "trabalho", "preferencias"];
  const DEFAULT_NICKNAME = "Usuário";
  /** O mesmo texto e o mesmo limite que o backend põe no começo do chat. */
  const CHAT_LIMIT = 4000;
  const PREAMBLE_HEADER = "Sobre a pessoa com quem você conversa (ela escreveu isto em Personalização):";
  const PREAMBLE_LABELS = [["nome", "Como chamar"], ["trabalho", "O que faz"], ["preferencias", "Como prefere as respostas"]];
  let dirty = false;

  const savedValue = key => { const fact = state.data.profile.find(f => f.key === key); return fact ? fact.value : ""; };
  /** O nome gravado: o apelido, se não for o padrão; senão o fato `nome`. */
  const savedNickname = () => currentNickname !== DEFAULT_NICKNAME ? currentNickname.trim() : "";
  const savedName = () => savedNickname() || savedValue("nome").trim();

  /* ---- Formulário ---- */
  function factRow(key, value, isNew) {
    const keyInput = h("input", { class: "settings-input mem-fact__key", type: "text", maxlength: 64, value: key, placeholder: "Assunto (ex.: cidade)",
      "aria-label": "Assunto do fato", autocomplete: "off", spellcheck: "false" });
    keyInput.readOnly = !isNew;
    const valueInput = h("input", { class: "settings-input mem-fact__value", type: "text", maxlength: 2000, value, placeholder: "O que o modelo deve saber",
      "aria-label": "Fato" + (key ? ": " + key : ""), autocomplete: "off" });
    const remove = h("button", { type: "button", class: "pg-icon-btn mem-icon-btn", "aria-label": "Tirar este fato", title: "Tirar este fato" }, icon("#i-close"));
    const li = h("li", { class: "mem-fact", "data-key": key, "data-new": isNew ? "true" : null }, keyInput, valueInput, remove);
    remove.addEventListener("click", () => { li.remove(); markDirty(); });
    return li;
  }
  /** Põe no formulário o que está gravado e zera o rascunho. */
  function fill() {
    nameInput.value = savedName();
    workInput.value = savedValue("trabalho");
    styleInput.value = savedValue("preferencias");
    factsList.replaceChildren(...state.data.profile.filter(f => !FIXED_KEYS.includes(f.key)).map(f => factRow(f.key, f.value, false)));
    dirty = false;
    saveButton.disabled = true; resetButton.hidden = true; error.hidden = true;
  }
  function markDirty() {
    dirty = true;
    saveButton.disabled = false; resetButton.hidden = false; status.textContent = "";
    renderSize();
  }
  function render() {
    if (!state.loaded.profile) { setState(profileState, "Carregando…"); return; }
    if (state.errors.profile) { setState(profileState, state.errors.profile, () => reload("profile")); return; }
    setState(profileState, "");
    if (!dirty) fill(); // não apaga o que você está escrevendo
    renderSize();
  }

  /* ---- Quanto o chat recebe: o texto que o backend monta, calculado com o que está no formulário ---- */
  const oneLine = text => text.trim().replace(/\s*[\r\n]+\s*/g, " ");
  function preambleLines() {
    const fixed = { nome: nameInput.value, trabalho: workInput.value, preferencias: styleInput.value };
    const facts = [...factsList.querySelectorAll(".mem-fact")].map(row =>
      [row.querySelector(".mem-fact__key").value.trim(), row.querySelector(".mem-fact__value").value]);
    return [...PREAMBLE_LABELS.map(([key, label]) => [label, fixed[key]]), ...facts]
      .map(([label, value]) => [label, oneLine(value)])
      .filter(([label, value]) => label && value)
      .map(([label, value]) => `- ${label}: ${value}`);
  }
  function renderSize() {
    const lines = preambleLines();
    size.hidden = !lines.length;
    if (!lines.length) return;
    const chars = [...[PREAMBLE_HEADER, ...lines].join("\n")].length;
    size.textContent = !chatSwitch.checked ? "Desligado: o chat não recebe nada daqui."
      : chars > CHAT_LIMIT ? "Passa do limite de 4.000 caracteres: os últimos fatos ficam fora do chat."
      : `Ocupa cerca de ${Math.ceil(chars / 4).toLocaleString("pt-BR")} tokens em cada conversa do chat.`;
  }

  /* ---- Salvar ---- */
  function fail(text, field) {
    error.hidden = false; error.textContent = text;
    if (field) field.focus();
  }
  form.addEventListener("input", markDirty);
  form.querySelector("#personal-fact-add").addEventListener("click", () => {
    const row = factRow("", "", true);
    factsList.append(row); markDirty(); row.querySelector("input").focus();
  });
  resetButton.addEventListener("click", () => { fill(); renderSize(); status.textContent = ""; });
  form.addEventListener("submit", event => {
    event.preventDefault();
    const name = nameInput.value.trim();
    const ops = [];
    [["trabalho", workInput], ["preferencias", styleInput]].forEach(([key, input]) => {
      const value = input.value.trim();
      if (value === savedValue(key).trim()) return;
      ops.push(value ? () => Api.profileSet({ key, value }) : () => Api.profileDelete(key));
    });
    const kept = new Set();
    for (const row of factsList.querySelectorAll(".mem-fact")) {
      const keyInput = row.querySelector(".mem-fact__key"), valueInput = row.querySelector(".mem-fact__value");
      const key = keyInput.value.trim(), value = valueInput.value.trim();
      if (row.dataset.new && !key && !value) continue; // linha nova deixada em branco
      if (!key) return fail("Dê um assunto a cada fato.", keyInput);
      if (FIXED_KEYS.includes(key) || kept.has(key) || (row.dataset.new && state.data.profile.some(f => f.key === key))) {
        return fail(`O assunto "${key}" já existe.`, keyInput);
      }
      kept.add(key);
      if (!value) return fail(`Escreva o fato de "${key}" ou tire a linha.`, valueInput);
      if (value !== savedValue(key)) ops.push(() => Api.profileSet({ key, value }));
    }
    state.data.profile.filter(f => !FIXED_KEYS.includes(f.key) && !kept.has(f.key)).forEach(f => ops.push(() => Api.profileDelete(f.key)));
    const changed = ops.length > 0 || name !== savedNickname() || name !== savedValue("nome").trim();
    // o nome vai sempre para os dois lugares: o apelido (configurações) e o fato `nome` (perfil)
    if (name) ops.push(() => Api.profileSet({ key: "nome", value: name }));
    else if (savedValue("nome")) ops.push(() => Api.profileDelete("nome"));
    error.hidden = true;
    saveButton.disabled = true;
    currentNickname = name || DEFAULT_NICKNAME;
    renderProfile();
    saveSettings().then(saved => {
      if (!saved) throw "Não foi possível salvar o nome.";
      return ops.reduce((chain, op) => chain.then(op), Promise.resolve());
    }).then(() => {
      dirty = false;
      status.textContent = changed ? "Salvo." : "Nada mudou.";
      return reload("profile");
    }).catch(problem => { saveButton.disabled = false; fail(message(problem)); });
  });

  chatSwitch.addEventListener("change", renderSize);
  // as configurações chegam (ou mudam) depois deste arquivo: o nome e o interruptor vêm delas
  document.addEventListener("ia:settings", render);
  window.MemoryKit.onChange(render);
  render();
})();
