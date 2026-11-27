// Spike: React 19 + react-reconciler with a host config that builds a plain element tree (no DOM, no HTML string).
import React, { useState, useEffect, Suspense, use } from 'react';
import Reconciler from 'react-reconciler';
import { DefaultEventPriority, NoEventPriority } from 'react-reconciler/constants';

let currentPriority = NoEventPriority;
const host = {
  supportsMutation: true, supportsPersistence: false, supportsHydration: false, isPrimaryRenderer: true,
  noTimeout: -1, scheduleTimeout: setTimeout, cancelTimeout: clearTimeout,
  supportsMicrotasks: true, scheduleMicrotask: queueMicrotask,
  getRootHostContext: () => ({}), getChildHostContext: (p) => p,
  prepareForCommit: () => null, resetAfterCommit: () => {},
  createInstance: (type, props) => ({ type, props: clean(props), children: [] }),
  createTextInstance: (text) => ({ type: '#text', text }),
  appendInitialChild: (p, c) => p.children.push(c),
  finalizeInitialChildren: () => false,
  shouldSetTextContent: () => false,
  appendChild: (p, c) => p.children.push(c),
  appendChildToContainer: (p, c) => p.children.push(c),
  insertBefore: (p, c, b) => { const i = p.children.indexOf(b); p.children.splice(i, 0, c); },
  insertInContainerBefore: (p, c, b) => { const i = p.children.indexOf(b); p.children.splice(i, 0, c); },
  removeChild: (p, c) => { p.children.splice(p.children.indexOf(c), 1); },
  removeChildFromContainer: (p, c) => { p.children.splice(p.children.indexOf(c), 1); },
  commitUpdate: (inst, type, oldProps, newProps) => { inst.props = clean(newProps); },
  commitTextUpdate: (t, o, n) => { t.text = n; },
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
  prepareScopeUpdate: () => {}, getInstanceFromScope: () => null, setCurrentUpdatePriority2: () => {},
};
function clean(p) { const o = {}; for (const k in p) if (k !== 'children') o[k] = p[k]; return o; }
const reconciler = Reconciler(host);

function Counter() {
  const [n, setN] = useState(0);
  useEffect(() => {
    const id = setTimeout(() => setN((x) => x + 1), 250);
    return () => clearTimeout(id);
  }, [n]);
  return React.createElement('div', { 'data-id': 'c', style: { width: 100 + n * 10 } }, 'tick ', String(n));
}
let resolved = false;
const p = new Promise((r) => setTimeout(() => { resolved = true; r('loaded'); }, 400));
function Lazy() { const v = use(p); return React.createElement('span', null, v); }
function App() {
  return React.createElement('div', { 'data-id': 'root' },
    React.createElement(Counter),
    React.createElement(Suspense, { fallback: React.createElement('i', null, 'wait') }, React.createElement(Lazy)),
    ...Array.from({ length: 40 }, (_, i) => React.createElement('p', { key: i, 'data-id': 'p' + i }, 'row ' + i)));
}

const containers = [];
globalThis.__tree = (i) => JSON.stringify(containers[i]);
globalThis.__count = (i) => { let n = 0; const w = (x) => { n++; (x.children || []).forEach(w); }; w(containers[i]); return n; };
globalThis.__mountN = (n) => {
  for (let i = 0; i < n; i++) {
    const container = { type: 'root', children: [] };
    containers.push(container);
    const root = reconciler.createContainer(container, 0, null, false, null, 'r' + i, (e) => { throw e; }, () => {}, () => {}, () => {}, null);
    reconciler.updateContainer(React.createElement(App), root, null, () => {});
  }
};
