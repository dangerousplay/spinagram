// Tailwind v4 generator for slide decks: the official `compile()` with the four stylesheets embedded (no file system,
// no JS plugins). Bundled separately from runtime.js so a deck without Tailwind never evaluates it.
import { compile } from 'tailwindcss';
import indexCss from 'tailwindcss/index.css' with { type: 'text' };
import themeCss from 'tailwindcss/theme.css' with { type: 'text' };
import preflightCss from 'tailwindcss/preflight.css' with { type: 'text' };
import presetCss from '../slides-lib/tailwind.css' with { type: 'text' };
import utilitiesCss from 'tailwindcss/utilities.css' with { type: 'text' };

const sheets = { 'index.css': indexCss, 'theme.css': themeCss, 'preflight.css': preflightCss, 'utilities.css': utilitiesCss };
const PRESET = '@spinagram/slides/tailwind.css';
const stylesheet = (id) => {
  if (id === PRESET) return { path: 'virtual:spinagram/tailwind.css', base: '/', content: presetCss };
  const m = /^(?:tailwindcss(?:\/(\w+)(?:\.css)?)?|\.\/(\w+)\.css)$/.exec(id);
  if (!m) return null;
  const name = (m[1] || m[2] || 'index') + '.css';
  return Object.prototype.hasOwnProperty.call(sheets, name) ? { path: 'virtual:tailwindcss/' + name, base: '/', content: sheets[name] } : null;
};

const systems = {};
const failures = {};
globalThis.__sp_tw_version = '__TW_VERSION__';
// __sp_tw_compile(key, css): compiles the design system once per key (the caller hashes the deck CSS).
globalThis.__sp_tw_compile = (key, css) => {
  if (systems[key] || failures[key]) return;
  compile(css, {
    base: '/',
    loadStylesheet: async (id, base) => {
      const s = stylesheet(id);
      if (!s) throw new Error('unresolved @import "' + id + '": only tailwindcss, tailwindcss/theme, tailwindcss/preflight and tailwindcss/utilities are built in');
      return s;
    },
    loadModule: async (id) => { throw new Error('JS plugins and configs are not supported (' + id + ')'); },
  }).then((c) => { systems[key] = c; }, (e) => { failures[key] = String((e && e.message) || e); });
};
globalThis.__sp_tw_ready = (key) => (systems[key] ? 'ok' : failures[key] ? 'error:' + failures[key] : 'pending');
globalThis.__sp_tw_build = (key, candidatesJson) => systems[key].build(JSON.parse(candidatesJson));
