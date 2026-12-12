"use strict";
/* Visual preferences only; model, engine and permission hooks stay in the existing UI. */
(() => {
  const root = document.documentElement;
  const toggle = document.querySelector('#ahri-theme');
  const select = document.querySelector('#theme-select');
  const storageKey = 'ia_sh_2.ahri-glass.v2';
  const preferences = ['light', 'dark', 'system'];
  const systemDark = matchMedia('(prefers-color-scheme: dark)');
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(storageKey) || '{}') || {}; } catch { /* storage is optional */ }
  // the stored choice: light, dark or system (follows Windows); light when nothing was saved
  let preference = preferences.includes(saved.theme) ? saved.theme : 'light';
  const resolved = () => preference === 'system' ? (systemDark.matches ? 'dark' : 'light') : preference;

  function render() {
    const dark = resolved() === 'dark';
    root.dataset.theme = dark ? 'dark' : 'light';
    // a barra de título do Windows acompanha o tema (o Api carrega antes deste arquivo)
    if (window.Api) Api.windowTheme(dark).catch(() => {});
    toggle.setAttribute('aria-pressed', String(dark));
    toggle.setAttribute('aria-label', dark ? 'Usar tema claro' : 'Usar tema escuro');
    toggle.title = dark ? 'Usar tema claro' : 'Usar tema escuro';
    select.value = preference;
  }
  function setPreference(value) {
    withTransition('theme', () => {
      preference = value;
      render();
      try { localStorage.setItem(storageKey, JSON.stringify({ theme: preference })); } catch { /* private/file mode can deny persistence */ }
    });
  }
  // the sidebar button picks the opposite of what is on screen
  toggle.addEventListener('click', () => setPreference(resolved() === 'dark' ? 'light' : 'dark'));
  select.addEventListener('change', () => setPreference(select.value));
  // in system mode the theme follows Windows live
  systemDark.addEventListener('change', () => { if (preference === 'system') render(); });
  document.querySelectorAll('.pg-composer__input').forEach(input => {
    const resize = () => { input.style.height = 'auto'; input.style.height = Math.min(input.scrollHeight, 180) + 'px'; };
    input.addEventListener('input', resize);
    input.form.addEventListener('submit', () => requestAnimationFrame(resize));
  });
  render();
})();
