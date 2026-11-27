// Slide runtime: React 19 + react-reconciler with a host config that builds a plain element tree (design §4.4, §5.3).
// Bundled with bun into runtime.js (see build.sh); the same file runs in Boa natively and in the browser on WASM.
import * as React from 'react';
import * as jsxRuntime from 'react/jsx-runtime';
import Reconciler from 'react-reconciler';
import { DefaultEventPriority, NoEventPriority } from 'react-reconciler/constants';

// jsx wrapper: React does not hand `key` to host config, but stable element ids are built from keys (design §5.2).
const keyed = (fn) => (type, props, key) => fn(type, typeof type === 'string' && key != null ? { ...props, __key: String(key) } : props, key);
const jsxModule = { Fragment: jsxRuntime.Fragment, jsx: keyed(jsxRuntime.jsx), jsxs: keyed(jsxRuntime.jsxs), jsxDEV: keyed(jsxRuntime.jsx) };

const errors = [];
let currentPriority = NoEventPriority;
function toEl(type, props) {
  const el = { type, props: {}, children: [] };
  for (const k in props) {
    if (k === 'children' || props[k] === undefined || props[k] === null) continue;
    if (k === '__key') el.key = props[k];
    else if (k === 'id') el.id = String(props[k]);
    else el.props[k] = props[k];
  }
  return el;
}
const host = {
  supportsMutation: true, supportsPersistence: false, supportsHydration: false, isPrimaryRenderer: true,
  noTimeout: -1, scheduleTimeout: setTimeout, cancelTimeout: clearTimeout,
  supportsMicrotasks: true, scheduleMicrotask: queueMicrotask,
  getRootHostContext: () => ({}), getChildHostContext: (p) => p,
  prepareForCommit: () => null, resetAfterCommit: () => {},
  createInstance: (type, props) => toEl(type, props),
  createTextInstance: (text) => ({ type: '#text', text }),
  appendInitialChild: (p, c) => p.children.push(c),
  finalizeInitialChildren: () => false,
  shouldSetTextContent: () => false,
  appendChild: (p, c) => p.children.push(c),
  appendChildToContainer: (p, c) => p.children.push(c),
  insertBefore: (p, c, b) => { p.children.splice(p.children.indexOf(b), 0, c); },
  insertInContainerBefore: (p, c, b) => { p.children.splice(p.children.indexOf(b), 0, c); },
  removeChild: (p, c) => { p.children.splice(p.children.indexOf(c), 1); },
  removeChildFromContainer: (p, c) => { p.children.splice(p.children.indexOf(c), 1); },
  commitUpdate: (inst, type, oldProps, newProps) => { const n = toEl(type, newProps); inst.props = n.props; inst.key = n.key; inst.id = n.id; },
  commitTextUpdate: (t, oldText, newText) => { t.text = newText; },
  clearContainer: (c) => { c.children.length = 0; },
  getPublicInstance: (i) => i, preparePortalMount: () => {},
  getCurrentUpdatePriority: () => currentPriority,
  setCurrentUpdatePriority: (p) => { currentPriority = p; },
  resolveUpdatePriority: () => (currentPriority === NoEventPriority ? DefaultEventPriority : currentPriority),
  resolveEventType: () => null, resolveEventTimeStamp: () => performance.now(),
  shouldAttemptEagerTransition: () => false, trackSchedulerEvent: () => {},
  maySuspendCommit: () => false, preloadInstance: () => true, startSuspendingCommit: () => {}, suspendInstance: () => {},
  waitForCommitToBeReady: () => null, NotPendingTransition: null, HostTransitionContext: React.createContext(null),
  resetFormInstance: () => {}, requestPostPaintCallback: () => {}, detachDeletedInstance: () => {},
  hideInstance: () => {}, unhideInstance: () => {}, hideTextInstance: () => {}, unhideTextInstance: () => {},
  getInstanceFromNode: () => null, beforeActiveInstanceBlur: () => {}, afterActiveInstanceBlur: () => {},
  prepareScopeUpdate: () => {}, getInstanceFromScope: () => null,
};
const reconciler = Reconciler(host);

// Module registry (filled by the linked deck script: design §4.2).
const defs = new Map();
const cache = new Map();
const runtimeModules = { react: React, 'react/jsx-runtime': jsxModule, 'react/jsx-dev-runtime': jsxModule };
globalThis.__sp_get = (obj, name, getter) => Object.defineProperty(obj, name, { enumerable: true, configurable: true, get: getter });
globalThis.__sp_define = (id, map, fn) => { defs.set(id, { map, fn }); };
function load(id) {
  if (cache.has(id)) return cache.get(id).exports;
  const def = defs.get(id);
  if (!def) throw new Error('module not found: ' + id);
  const mod = { exports: {} };
  cache.set(id, mod);
  const require = (spec) => {
    const target = def.map[spec];
    if (target === '__css') return {};
    if (target && Object.prototype.hasOwnProperty.call(runtimeModules, target)) return runtimeModules[target];
    if (target) return load(target);
    throw new Error('unresolved import ' + spec + ' in ' + id);
  };
  def.fn(require, mod.exports);
  return mod.exports;
}
globalThis.__sp_load = load;
globalThis.__sp_provide = (name, value) => { runtimeModules[name] = value; };

const roots = new Map();
globalThis.__sp_data = globalThis.__sp_data || {};
globalThis.__sp_prov = globalThis.__sp_prov || [];
// __sp_deck(entry): the deck.tsx default export without rendering (design §4.1): sources, slide ids and notes.
globalThis.__sp_deck = (entry) => {
  const d = load(entry).default;
  if (!d || !Array.isArray(d.slides)) throw new Error('deck.tsx must export default defineDeck({ slides: [...] })');
  return JSON.stringify({ title: d.title || '', theme: d.theme || 'default', data: d.data || {}, slides: d.slides.map((s) => ({ id: s.id, notes: s.notes || '' })) });
};
globalThis.__sp_set_data = (json) => { globalThis.__sp_data = JSON.parse(json); };
globalThis.__sp_take_prov = (slideId) => JSON.stringify(globalThis.__sp_prov.filter((p) => p.slide === slideId));
// __sp_mount_slide(entry, index): mounts slide `index` of the deck (its component, its props).
globalThis.__sp_mount_slide = (entry, index) => {
  const s = load(entry).default.slides[index];
  mountComponent(s.id, s.component, s.props || {});
};
// __sp_mount(slideId, moduleId, exportName, propsJson): renders the slide component into its own root.
globalThis.__sp_mount = (slideId, moduleId, exportName, propsJson) => {
  const Comp = load(moduleId)[exportName];
  if (typeof Comp !== 'function') throw new Error('export `' + exportName + '` of ' + moduleId + ' is not a component');
  mountComponent(slideId, Comp, propsJson ? JSON.parse(propsJson) : {});
};
function mountComponent(slideId, Comp, props) {
  globalThis.__sp_current = slideId;
  const container = { type: '#root', props: {}, children: [] };
  const root = reconciler.createContainer(container, 0, null, false, null, slideId,
    (e) => { errors.push({ slide: slideId, message: String((e && e.message) || e), stack: String((e && e.stack) || '') }); },
    (e) => { errors.push({ slide: slideId, message: String((e && e.message) || e), stack: String((e && e.stack) || '') }); },
    () => {}, () => {}, null);
  roots.set(slideId, { container, root });
  reconciler.updateContainer(React.createElement(Comp, props), root, null, () => {});
}
const plain = (n) => (n.type === '#text' ? n.text : { type: n.type, key: n.key, id: n.id, props: n.props, children: n.children.map(plain) });
globalThis.__sp_tree = (slideId) => {
  const r = roots.get(slideId);
  if (!r) return 'null';
  const kids = r.container.children.map(plain);
  return JSON.stringify(kids.length === 1 && typeof kids[0] !== 'string' ? kids[0] : { type: 'div', props: {}, children: kids });
};
globalThis.__sp_errors = () => JSON.stringify(errors.splice(0));
