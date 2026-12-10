"use strict";
/*
 * Anexos do chat (decisão do dono, 05/12): o + do compositor escolhe fotos e vídeos do computador
 * (ou cola uma imagem na caixa de texto).
 * - A foto é reduzida aqui (lado maior até 1536 px, JPEG). O vídeo vira até 8 quadros (768 px),
 *   tirados em intervalos iguais. Cada anexo leva uma miniatura para a conversa.
 * - Só o modo chat envia anexos, e só para um modelo que lê imagens (`vision` na lista de modelos).
 *   O backend confere tudo de novo antes de gravar.
 * - Nada sai do computador: os arquivos vão para o servidor local, como o texto.
 * Texto entra por textContent e as imagens por data URL (a CSP permite img-src data: e blob:).
 * Carregado depois de ligacao.js (selectedModel, inAgentMode, toast) e antes de conversas.js.
 */
(() => {
  const MAX_ITEMS = 6;
  const PHOTO_EDGE = 1536;
  const FRAME_EDGE = 768;
  const THUMB_EDGE = 240;
  const MAX_FRAMES = 8;
  const MAX_IMAGE_BYTES = 20 * 1024 * 1024;  // a foto é reduzida a 1536 px; passar disso é um arquivo fora do comum
  const MAX_VIDEO_BYTES = 200 * 1024 * 1024; // o vídeo é lido por quadros, não inteiro; ainda assim, há um teto
  const STEP_TIMEOUT = 10000;
  const picker = document.querySelector("#attach-input");
  const lists = new Map(); // formulário -> anexos ({ id, kind, name, thumb, frames, ready })
  let pickingFor = null;
  let nextId = 1;

  function h(tag, attrs, ...children) {
    const el = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs || {})) {
      if (value === null || value === undefined || value === false) continue;
      if (key === "class") el.className = value;
      else if (key === "text") el.textContent = value;
      else el.setAttribute(key, value === true ? "" : String(value));
    }
    el.append(...children.filter(Boolean));
    return el;
  }
  const listOf = form => { if (!lists.has(form)) lists.set(form, []); return lists.get(form); };

  /** Por que o + não pode anexar agora (ou null, se pode). */
  function blocked() {
    if (inAgentMode()) return "Fotos e vídeos só vão no modo chat.";
    const model = selectedModel();
    if (!model) return "Nenhum modelo disponível.";
    if (!model.vision) return "O " + model.name + " não lê imagens. Escolha um modelo com visão.";
    return null;
  }
  function syncButtons() {
    const reason = blocked();
    document.querySelectorAll("[data-attach]").forEach(button => {
      button.hidden = inAgentMode();
      button.setAttribute("aria-disabled", String(Boolean(reason)));
      button.title = reason || "Anexar fotos e vídeos. Vídeos viram até " + MAX_FRAMES + " quadros.";
    });
  }

  /* ---- Ler os arquivos ---- */
  function timeout(promise, what) {
    return Promise.race([promise, new Promise((_, reject) => setTimeout(() => reject(new Error(what)), STEP_TIMEOUT))]);
  }
  function once(target, ok, what) {
    return timeout(new Promise((resolve, reject) => {
      const done = () => { target.removeEventListener(ok, done); target.removeEventListener("error", fail); resolve(); };
      const fail = () => { target.removeEventListener(ok, done); target.removeEventListener("error", fail); reject(new Error(what)); };
      target.addEventListener(ok, done); target.addEventListener("error", fail);
    }), what);
  }
  /** Desenha a fonte com o lado maior até `edge` e devolve um JPEG em data URL. */
  function draw(source, width, height, edge, quality) {
    const scale = Math.min(1, edge / Math.max(width, height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = "#fff"; // a transparência de um PNG vira branco, não preto
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(source, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL("image/jpeg", quality);
  }
  async function readPhoto(file) {
    const url = URL.createObjectURL(file);
    try {
      const img = new Image();
      img.src = url;
      await once(img, "load", "imagem");
      const { naturalWidth: w, naturalHeight: hgt } = img;
      return { kind: "image", thumb: draw(img, w, hgt, THUMB_EDGE, 0.8), frames: [{ data: draw(img, w, hgt, PHOTO_EDGE, 0.86), atMs: null }] };
    } finally { URL.revokeObjectURL(url); }
  }
  async function readVideo(file) {
    const url = URL.createObjectURL(file);
    const video = document.createElement("video");
    video.muted = true; video.preload = "auto"; video.playsInline = true;
    try {
      video.src = url;
      await once(video, "loadeddata", "vídeo");
      // um WebM gravado pelo navegador não diz a duração: ir ao fim faz o vídeo descobri-la
      if (video.duration === Infinity) {
        video.currentTime = Number.MAX_SAFE_INTEGER;
        await once(video, "seeked", "vídeo");
      }
      const duration = video.duration;
      if (!Number.isFinite(duration) || duration <= 0 || !video.videoWidth) throw new Error("vídeo");
      const count = Math.max(1, Math.min(MAX_FRAMES, Math.ceil(duration / 3)));
      const frames = [];
      let thumb = null;
      for (let i = 0; i < count; i++) {
        const at = duration * (i + 0.5) / count;
        video.currentTime = at;
        await once(video, "seeked", "vídeo");
        const { videoWidth: w, videoHeight: hgt } = video;
        if (!thumb) thumb = draw(video, w, hgt, THUMB_EDGE, 0.8);
        frames.push({ data: draw(video, w, hgt, FRAME_EDGE, 0.82), atMs: Math.round(at * 1000) });
      }
      return { kind: "video", thumb, frames };
    } finally { video.removeAttribute("src"); video.load(); URL.revokeObjectURL(url); }
  }

  function add(form, files) {
    const reason = blocked();
    if (reason) { toast(reason); return; }
    const list = listOf(form);
    // quem fica de fora entra numa lista só, com o motivo de cada um, e vira um aviso só
    const skipped = [];
    const usable = [];
    for (const file of files) {
      const name = file.name || "anexo";
      const video = file.type.startsWith("video/");
      if (!video && !file.type.startsWith("image/")) skipped.push(name + " (não é foto nem vídeo)");
      else if (file.size > (video ? MAX_VIDEO_BYTES : MAX_IMAGE_BYTES)) skipped.push(name + " (passa de " + (video ? "200" : "20") + " MB)");
      else usable.push(file);
    }
    const room = Math.max(0, MAX_ITEMS - list.length);
    usable.slice(room).forEach(file => skipped.push((file.name || "anexo") + " (limite de " + MAX_ITEMS + " anexos por mensagem)"));
    if (skipped.length) {
      const shown = skipped.slice(0, 3).join(", ") + (skipped.length > 3 ? " e mais " + (skipped.length - 3) : "");
      toast(skipped.length === 1 ? "1 arquivo ficou de fora: " + shown + "." : skipped.length + " arquivos ficaram de fora: " + shown + ".");
    }
    usable.slice(0, room).forEach(file => {
      const item = { id: nextId++, kind: file.type.startsWith("video/") ? "video" : "image", name: file.name || "anexo", thumb: null, frames: [], ready: false };
      list.push(item);
      (item.kind === "video" ? readVideo(file) : readPhoto(file)).then(read => {
        if (!listOf(form).includes(item)) return; // tirado antes de ficar pronto
        Object.assign(item, read, { ready: true });
        render(form);
      }).catch(() => {
        remove(form, item);
        toast("Não foi possível abrir “" + item.name + "”." + (item.kind === "video" ? " O formato do vídeo pode não ser aceito." : ""));
      });
    });
    render(form);
  }
  function remove(form, item) {
    const list = listOf(form);
    const at = list.indexOf(item);
    if (at >= 0) list.splice(at, 1);
    render(form);
  }

  /* ---- A fileira acima do texto ---- */
  function render(form) {
    const tray = form.querySelector("[data-attach-tray]");
    const list = listOf(form);
    tray.replaceChildren(...list.map(item => {
      const label = (item.kind === "video" ? "Vídeo " : "Foto ") + item.name;
      const tile = h("div", { class: "attach-item", "data-kind": item.kind, "data-state": item.ready ? "ready" : "loading", title: item.name, role: "listitem", "aria-label": label + (item.ready ? "" : ", preparando") });
      if (item.thumb) tile.append(h("img", { src: item.thumb, alt: "" }));
      if (item.kind === "video") tile.append(h("span", { class: "attach-item__badge", "aria-hidden": "true" }, icon("#i-play")));
      const x = h("button", { type: "button", class: "attach-item__remove", "aria-label": "Tirar " + item.name }, icon("#i-close"));
      x.addEventListener("click", () => { remove(form, item); form.querySelector("textarea").focus(); });
      tile.append(x);
      return tile;
    }));
    tray.hidden = !list.length;
    updateForms();
  }

  /* ---- Ligações ---- */
  document.querySelectorAll("[data-attach]").forEach(button => button.addEventListener("click", () => {
    const reason = blocked();
    if (reason) { toast(reason); return; }
    pickingFor = button.closest("form");
    picker.value = "";
    picker.click();
  }));
  picker.addEventListener("change", () => {
    if (pickingFor && picker.files.length) add(pickingFor, picker.files);
    pickingFor = null;
  });
  document.querySelectorAll(".pg-composer textarea").forEach(area => area.addEventListener("paste", event => {
    const files = [...(event.clipboardData ? event.clipboardData.files : [])].filter(file => /^(image|video)\//.test(file.type));
    if (!files.length || inAgentMode()) return;
    event.preventDefault();
    add(area.form, files);
  }));
  /* Arrastar e soltar sobre o compositor: o mesmo caminho do + e do colar (add) */
  document.querySelectorAll(".pg-composer").forEach(form => {
    const hasFiles = event => [...(event.dataTransfer ? event.dataTransfer.types : [])].includes("Files");
    let depth = 0;
    const setDrop = on => { if (on) form.dataset.drop = "true"; else delete form.dataset.drop; };
    form.addEventListener("dragenter", event => { if (!hasFiles(event)) return; event.preventDefault(); depth++; setDrop(true); });
    form.addEventListener("dragover", event => {
      if (!hasFiles(event)) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = inAgentMode() ? "none" : "copy";
    });
    form.addEventListener("dragleave", event => { if (!hasFiles(event)) return; depth = Math.max(0, depth - 1); if (!depth) setDrop(false); });
    form.addEventListener("drop", event => {
      if (!hasFiles(event)) return;
      event.preventDefault(); depth = 0; setDrop(false);
      if (event.dataTransfer.files.length) add(form, event.dataTransfer.files);
    });
  });
  // o modelo ou o modo mudou: o + acompanha; no agente, os anexos não vão e saem da fileira
  document.addEventListener("ia:model", () => {
    syncButtons();
    if (!inAgentMode()) return;
    let had = false;
    lists.forEach((list, form) => { if (list.length) { had = true; list.length = 0; render(form); } });
    if (had) toast("Fotos e vídeos só vão no modo chat; os anexos saíram.");
  });

  /** Miniaturas de anexos já enviados, para o balão da mensagem. */
  function strip(attachments) {
    return h("div", { class: "msg-attachments", role: "list", "aria-label": "Anexos" },
      ...attachments.map(item => {
        const tile = h("div", { class: "msg-attachment", "data-kind": item.kind, role: "listitem", title: item.name,
          "aria-label": (item.kind === "video" ? "Vídeo " : "Foto ") + item.name });
        tile.append(h("img", { src: item.thumb, alt: "" }));
        if (item.kind === "video") tile.append(h("span", { class: "attach-item__badge", "aria-hidden": "true" }, icon("#i-play")));
        return tile;
      }));
  }

  window.Attachments = {
    /** Quantos anexos o compositor tem. */
    count: form => listOf(form).length,
    /** Ainda há anexo sendo preparado. */
    busy: form => listOf(form).some(item => !item.ready),
    /** Por que os anexos não podem ir agora (ou null). */
    blocked: form => (listOf(form).length ? blocked() : null),
    /** Os anexos prontos, no formato do backend. */
    take: form => listOf(form).filter(item => item.ready).map(({ kind, name, thumb, frames }) => ({ kind, name, thumb, frames })),
    /** Esvazia a fileira (depois do envio). */
    clear: form => { listOf(form).length = 0; render(form); },
    strip
  };
  syncButtons();
})();
