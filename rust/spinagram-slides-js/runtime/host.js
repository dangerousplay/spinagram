// Deterministic host for the slide runtime: a virtual clock, timers, rAF and microtasks. The embedder drives it with
// __host.step(limit). Nothing here reads a wall clock (design §4.4, ANI-R2).
globalThis.__host = (() => {
  let now = 0, seq = 0;
  const q = [];
  const add = (fn, ms, every) => { const id = ++seq; q.push({ id, t: now + Math.max(0, +ms || 0), fn, every }); return id; };
  globalThis.setTimeout = (fn, ms, ...a) => add(() => fn(...a), ms, 0);
  globalThis.setInterval = (fn, ms, ...a) => add(() => fn(...a), ms, Math.max(1, +ms || 1));
  globalThis.clearTimeout = globalThis.clearInterval = (id) => { const i = q.findIndex((x) => x.id === id); if (i >= 0) q.splice(i, 1); };
  globalThis.requestAnimationFrame = (fn) => add(() => fn(now), 1000 / 60 - (now % (1000 / 60)), 0);
  globalThis.cancelAnimationFrame = globalThis.clearTimeout;
  globalThis.performance = { now: () => now };
  const epoch = 1767225600000; // 2026-01-01T00:00:00Z: Date.now() is virtual too
  const RealDate = Date;
  globalThis.Date = class extends RealDate {
    constructor(...a) { if (a.length) super(...a); else super(epoch + Math.floor(now)); }
    static now() { return epoch + Math.floor(now); }
  };
  if (typeof globalThis.queueMicrotask !== 'function') globalThis.queueMicrotask = (fn) => { Promise.resolve().then(fn); };
  if (typeof globalThis.console === 'undefined') globalThis.console = { log() {}, warn() {}, error() {}, info() {}, debug() {} };
  return {
    now: () => now,
    pending: () => q.length,
    step(limit) {
      if (!q.length) return -1;
      q.sort((a, b) => a.t - b.t || a.id - b.id);
      const x = q[0];
      if (x.t > limit) return -2;
      q.shift(); now = Math.max(now, x.t);
      if (x.every) q.push({ ...x, t: now + x.every });
      x.fn();
      return now;
    },
  };
})();
