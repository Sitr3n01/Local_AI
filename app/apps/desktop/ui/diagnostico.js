"use strict";
/*
 * O diagnóstico (Configurações → Modelos e agentes) e a abertura com o Windows (Preferências).
 * O diagnóstico diz o que o app precisa no computador, o que falta e o conserto de cada item:
 * instalar os motores do agente ou escolher de novo a pasta padrão. Ele vive só nas
 * configurações: o início não mostra pendências (lançamento, 09/12).
 * Todo texto entra no DOM por textContent.
 */
(() => {
  const list = document.querySelector("#diag-list");
  const summary = document.querySelector("#diag-summary");
  const runButton = document.querySelector("#diag-run");
  const panel = document.querySelector("#settings-ambiente");
  let running = null;   // a leitura em andamento (uma por vez)

  function h(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function fixButton(item) {
    if (!item.fix) return null;
    if (item.fix.kind === "installEngines") {
      const button = h("button", "pg-btn", "Instalar");
      button.type = "button";
      button.addEventListener("click", () => {
        button.disabled = true;
        button.textContent = "Instalando…";
        summary.textContent = "Instalando os motores. Isso baixa cerca de 1 GB do npm e pode levar alguns minutos.";
        Api.enginesInstall()
          .then(() => { toast("Motores instalados."); return check(); })
          .catch(problem => { failure(problem); button.disabled = false; button.textContent = "Tentar de novo"; check(true); });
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

})();
