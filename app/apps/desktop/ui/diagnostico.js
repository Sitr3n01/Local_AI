"use strict";
/*
 * O diagnóstico (Configurações → Modelos e agentes) e a abertura com o Windows (Geral).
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
  let items = [];       // a última leitura, para redesenhar sem ler de novo
  let installing = false;          // a instalação dos motores em andamento
  const fixErrors = new Map();     // fix.kind -> a falha da última tentativa (a nova leitura não a apaga)

  function h(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function fixButton(item) {
    if (!item.fix) return null;
    if (item.fix.kind === "installEngines") {
      const button = h("button", "pg-btn", installing ? "Instalando…" : fixErrors.has("installEngines") ? "Tentar de novo" : "Instalar");
      button.type = "button";
      button.disabled = installing;
      button.addEventListener("click", () => {
        installing = true;
        fixErrors.delete("installEngines");
        show(items);
        Api.enginesInstall()
          .then(() => { installing = false; toast("Motores instalados."); return check(); })
          .catch(problem => {
            installing = false;
            const message = typeof problem === "string" ? problem : (problem && problem.message) || "A instalação falhou.";
            fixErrors.set("installEngines", message);
            show(items); // sai do "Instalando…" já; a leitura seguinte não apaga a falha (row)
            check(true);
          });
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
    const failed = !item.ok && item.fix && fixErrors.get(item.fix.kind);
    if (failed) text.append(h("small", "diag-error", "A instalação falhou: " + failed));
    const state = h("span", "diag-state", item.ok ? "Pronto" : "Falta");
    const end = item.ok ? state : h("span", "diag-fix");
    if (!item.ok) { end.append(state); const fix = fixButton(item); if (fix) end.append(fix); }
    const el = h("div", "settings-row diag-row");
    el.dataset.state = item.ok ? "ok" : "fix";
    el.dataset.item = item.id;
    el.append(text, end);
    return el;
  }

  /** O tamanho do download, se o item o informa (fix.sizeBytes); senão, o texto de sempre. */
  function installNote(all) {
    const entry = all.find(i => i.fix && i.fix.kind === "installEngines");
    const bytes = Number(entry && entry.fix.sizeBytes);
    if (!Number.isFinite(bytes) || bytes <= 0) return "Isso baixa cerca de 1 GB do npm e pode levar alguns minutos.";
    const size = bytes >= 1e9 ? (bytes / 1e9).toLocaleString("pt-BR", { maximumFractionDigits: 1 }) + " GB" : Math.max(1, Math.round(bytes / 1e6)) + " MB";
    return "Isso baixa cerca de " + size + " do npm e pode levar alguns minutos.";
  }
  function show(next) {
    items = next;
    document.dispatchEvent(new CustomEvent("ia:diagnostics", { detail: next })); // o menu Motor marca os que faltam
    list.replaceChildren(...items.map(row));
    const missing = items.filter(i => !i.ok);
    const blocking = missing.filter(i => !i.agentOnly);
    const ready = items.length - missing.length;
    if (!missing.some(i => i.fix && i.fix.kind === "installEngines")) installing = false;
    summary.textContent = installing ? "Instalando os motores. " + installNote(items)
      : !missing.length ? "Tudo pronto."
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

  /* ---- Abertura com o Windows (Geral) ---- */
  const startup = document.querySelector("#start-with-windows");
  function showStartup(state) { startup.checked = Boolean(state.withWindows); }
  startup.addEventListener("change", () => {
    const on = startup.checked;
    startup.disabled = true;
    Api.startupSet(on)
      .then(state => {
        showStartup(state);
        toast(on ? "Abre com o Windows." : "Não abre mais com o Windows.");
      })
      .catch(problem => { startup.checked = !on; failure(problem); })
      .finally(() => { startup.disabled = false; });
  });
  Api.startupGet().then(showStartup).catch(() => {});

})();
