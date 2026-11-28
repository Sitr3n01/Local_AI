"use strict";
/* Visual preferences only; model, engine and permission hooks stay in the existing UI. */
(() => {
  const root = document.documentElement;
  const theme = document.querySelector('#ahri-theme');
  const storageKey = 'ia_sh_2.ahri-glass.v2';
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(storageKey) || '{}') || {}; } catch { /* storage is optional */ }
  root.dataset.theme = saved.theme === 'dark' ? 'dark' : 'light';

  function render() {
    const dark = root.dataset.theme === 'dark';
    theme.setAttribute('aria-pressed', String(dark));
    theme.setAttribute('aria-label', dark ? 'Usar tema claro' : 'Usar tema escuro');
    theme.title = dark ? 'Usar tema claro' : 'Usar tema escuro';
    document.querySelectorAll('[data-theme-name]').forEach(label => { label.textContent = dark ? 'Escuro' : 'Claro'; });
    document.querySelectorAll('[data-theme-option]').forEach(option => {
      option.setAttribute('aria-checked', String(option.dataset.themeOption === root.dataset.theme));
    });
  }
  function save() {
    render();
    try {
      localStorage.setItem(storageKey, JSON.stringify({
        theme: root.dataset.theme
      }));
    } catch { /* private/file mode can deny persistence */ }
  }
  theme.addEventListener('click', () => { root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark'; save(); });
  document.querySelectorAll('[data-theme-option]').forEach(option => option.addEventListener('click', () => {
    const value = option.dataset.themeOption;
    if (value !== 'light' && value !== 'dark') return;
    root.dataset.theme = value;
    save();
    closeComposerMenu('#appearance-menu');
  }));
  document.querySelectorAll('.pg-composer__input').forEach(input => {
    const resize = () => { input.style.height = 'auto'; input.style.height = Math.min(input.scrollHeight, 180) + 'px'; };
    input.addEventListener('input', resize);
    input.form.addEventListener('submit', () => requestAnimationFrame(resize));
  });
  render();
})();
