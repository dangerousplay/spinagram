// Instantiates a probe wasm (no wasm-bindgen) in bun/node and times run() on the three slides.
import { readFileSync } from 'node:fs';
const [wasmPath] = process.argv.slice(2);
const bytes = readFileSync(wasmPath);
const mod = await WebAssembly.compile(bytes);
const imports = {};
for (const i of WebAssembly.Module.imports(mod)) {
  imports[i.module] ??= {};
  imports[i.module][i.name] = i.kind === 'function' ? (...a) => 0 : undefined;
}
const inst = await WebAssembly.instantiate(mod, imports);
const e = inst.exports;
const here = new URL('.', import.meta.url).pathname;
const put = (buf) => { const p = e.alloc(buf.length); new Uint8Array(e.memory.buffer, p, buf.length).set(buf); return [p, buf.length]; };
const f1 = put(readFileSync(here + 'fonts/NotoSans-Regular.ttf')), f2 = put(readFileSync(here + 'fonts/NotoSans-Bold.ttf'));
for (const s of ['s1', 's2', 's3']) {
  const h = put(readFileSync(here + `slides/${s}.html`));
  const times = [];
  let r;
  for (let i = 0; i < 12; i++) { const t = performance.now(); r = e.run(h[0], h[1], f1[0], f1[1], f2[0], f2[1], 0n); times.push(performance.now() - t); }
  times.sort((a, b) => a - b);
  console.log(s, 'result', r, 'first', times[0].toFixed(1), 'median', times[6].toFixed(1), 'ms');
}
