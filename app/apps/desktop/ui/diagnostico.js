"use strict";
/*
 * O diagnóstico (Configurações → Modelos e agentes) e a abertura com o Windows (Preferências).
 * O diagnóstico diz o que o app precisa no computador, o que falta e o conserto de cada item: um
 * comando para copiar ou o seletor da pasta padrão. Na abertura do app, se algo faltar, uma linha
 * discreta embaixo do compositor do início leva até ele (decisões do dono, 04/12).
 * Todo texto entra no DOM por textContent.
 */
(() => {
  const list = document.querySelector("#diag-list");
  const summary = document.querySelector("#diag-summary");
  const runButton = document.querySelector("#diag-run");
  const firstRun = document.querySelector("#first-run");
  const firstRunText = document.querySelector("#first-run-text");
  const panel = document.querySelector("#settings-ambiente");
  let running = null;   // a leitura em andamento (uma por vez)

  function h(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }
  const plural = (n, one, many) => n === 1 ? one : many;

  function fixButton(item) {
    if (!item.fix) return null;
    if (item.fix.kind === "command") {
      const button = h("button", "pg-btn", "Copiar comando");
      button.type = "button";
      button.addEventListener("click", async () => {
        try { await navigator.clipboard.writeText(item.fix.command); toast("Comando copiado. Rode no PowerShell e depois toque em Conferir de novo."); }
        catch { toast("Não foi possível copiar. Selecione o comando para copiar."); }
      });
      return button;
    }
    if (item.fix.kind === "pickWorkdir") {
      const button = h("button", "pg-btn", "Escolher…");
      button.type = "button";
      // o mesmo botão da pasta padrão, logo abaixo: escolhe, grava e avisa o botão da pasta
      button.addEventListener("click", () => document.querySelector("#agent-workdir-pick").click());
      return button;
    }
    return null;
  }

  function row(item) {
    const text = h("span");
    text.append(item.label, h("small", null, item.detail));
    if (item.fix && item.fix.kind === "command") text.append(h("code", "diag-cmd", item.fix.command));
    const state = h("span", "diag-state", item.ok ? "Pronto" : "Falta");
    const end = item.ok ? state : h("span", "diag-fix");
    if (!item.ok) { end.append(state); const fix = fixButton(item); if (fix) end.append(fix); }
    const el = h("div", "settings-row diag-row");
    el.dataset.state = item.ok ? "ok" : "fix";
    el.dataset.item = item.id;
    el.append(text, end);
    return el;
  }

  function show(items) {
    list.replaceChildren(...items.map(row));
    const missing = items.filter(i => !i.ok);
    const blocking = missing.filter(i => !i.agentOnly);
    const ready = items.length - missing.length;
    summary.textContent = !missing.length ? "Tudo pronto."
      : `${ready} de ${items.length} itens prontos. ` + (blocking.length
        ? "O app precisa dos itens que faltam para funcionar."
        : "O chat já funciona; o modo agente precisa dos que faltam.");
    firstRun.hidden = !missing.length;
    firstRunText.textContent = blocking.length
      ? `${plural(blocking.length, "Falta 1 item", `Faltam ${blocking.length} itens`)} para o app funcionar.`
      : `${plural(missing.length, "Falta 1 item", `Faltam ${missing.length} itens`)} para o modo agente.`;
  }

  /** Confere de novo; `quiet` não mostra "Conferindo…" (a leitura da abertura). */
  function check(quiet = false) {
    if (running) return running;
    if (!quiet) { summary.textContent = "Conferindo…"; runButton.disabled = true; }
    running = Api.diagnostics()
      .then(show)
      .catch(problem => { summary.textContent = typeof problem === "string" ? problem : "Não foi possível conferir agora."; })
      .finally(() => { running = null; runButton.disabled = false; });
    return running;
  }
  runButton.addEventListener("click", () => check());
  // ao abrir Modelos e agentes, e quando a pasta padrão muda
  new MutationObserver(() => { if (dialog.open && !panel.hidden) check(true); }).observe(panel, { attributes: true, attributeFilter: ["hidden"] });
  document.addEventListener("ia:workspace", () => { if (dialog.open && !panel.hidden) check(true); });

  /* ---- Abertura com o Windows (Preferências) ---- */
  const startup = document.querySelector("#start-with-windows");
  function showStartup(state) { startup.checked = Boolean(state.withWindows); }
  startup.addEventListener("change", () => {
    const on = startup.checked;
    startup.disabled = true;
    Api.startupSet(on)
      .then(state => {
        showStartup(state);
        toast(on ? "O Local AI abre com o Windows, na bandeja. A bandeja antiga do servidor não abre mais sozinha."
          : "O Local AI não abre mais com o Windows. A bandeja antiga do servidor voltou como estava.");
      })
      .catch(problem => { startup.checked = !on; failure(problem); })
      .finally(() => { startup.disabled = false; });
  });
  Api.startupGet().then(showStartup).catch(() => {});

  // a primeira leitura, na abertura do app: a linha do início aparece só se algo faltar
  check(true);
})();
