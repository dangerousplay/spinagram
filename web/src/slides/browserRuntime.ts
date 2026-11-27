// Runs the slide runtime (React + reconciler + virtual-clock host) and a linked deck inside the browser's JS engine, then hands
// each element tree to the slides wasm (design §7). The runtime replaces timers, so it runs in a sandboxed scope here (and in
// a Web Worker in the page): the real `setTimeout` of the page is never touched.

export type Bundle = {
  script: string;
  css: string[];
  /** A style sheet imports tailwindcss: evaluate tailwind.js and build those sheets from the rendered trees. */
  tailwind?: boolean;
  entry: string;
  data: Record<string, unknown>;
  config: { slides: { id: string; notes: string }[] };
};
export type Tree = unknown;
export type Rendered = { id: string; tree: Tree | null; example: boolean; errors: string[]; pendingTimers: number };
export type SlidesWasm = {
  slidesRender: (id: string, tree: string, css: string, example: boolean, t: number) => string;
  slidesHtml?: (id: string, tree: string, example: boolean) => string;
};
export type SlideOut = { id: string; svg: string | null; html?: string | null; error: string | null; findings: { rule: string; severity: string; message: string }[] };

export const SETTLE_LIMIT_MS = 5000;
const MAX_STEPS = 200_000;

type Scope = { run: (code: string) => unknown };

/** Evaluates code with `scope` as the global object: unknown names fall through to the real globals. */
function sandbox(): Scope {
  const real = globalThis as unknown as Record<string | symbol, unknown>;
  // React's scheduler prefers setImmediate / MessageChannel over setTimeout: hide them so it uses the virtual timers
  const fake: Record<string | symbol, unknown> = { setImmediate: undefined, MessageChannel: undefined };
  const scope: object = new Proxy(fake, {
    has: (_t, k) => k !== "__c" && k !== "eval" && k !== "__s",
    get: (t, k) => (k === Symbol.unscopables ? undefined : k === "globalThis" || k === "self" || k === "window" ? scope : k in t ? t[k] : real[k]),
    set: (t, k, v) => {
      t[k] = v;
      return true;
    },
  });
  // sloppy-mode function so `with` is allowed; the evaluated code may be strict internally
  const run = new Function("__s", "__c", "with (__s) { return eval(__c); }") as (s: object, c: string) => unknown;
  return { run: (code) => run(scope, code) };
}

const flush = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};

export class Session {
  private scope = sandbox();
  private ready = false;
  private twLoaded = false;
  constructor(private runtime: string, private bundle: Bundle) {}

  private ev(code: string): unknown {
    return this.scope.run(code);
  }

  private init(): void {
    if (this.ready) return;
    this.ev(this.runtime);
    this.ev(this.bundle.script);
    this.ev(`__sp_set_data(${JSON.stringify(JSON.stringify(this.bundle.data))})`);
    this.ready = true;
  }

  /** Expands every sheet that imports tailwindcss; a sheet Tailwind rejects is kept as written. */
  async tailwind(script: string, sheets: string[], candidates: string[]): Promise<string[]> {
    this.init();
    if (!this.twLoaded) {
      this.ev(script);
      this.twLoaded = true;
    }
    const out: string[] = [];
    for (const css of sheets) {
      if (!TAILWIND_IMPORT.test(css)) {
        out.push(css);
        continue;
      }
      const key = hashOf(css);
      this.ev(`__sp_tw_compile(${JSON.stringify(key)}, ${JSON.stringify(css)})`);
      await flush();
      out.push(this.ev(`__sp_tw_ready(${JSON.stringify(key)})`) === "ok" ? (this.ev(`__sp_tw_build(${JSON.stringify(key)}, ${JSON.stringify(JSON.stringify(candidates))})`) as string) : css);
    }
    return out;
  }

  /** Mounts slide `index`, advances the virtual clock until it settles and returns the element tree. */
  async renderSlide(index: number): Promise<Rendered> {
    this.init();
    const id = this.bundle.config.slides[index].id;
    const errors: string[] = [];
    try {
      this.ev(`__sp_mount_slide(${JSON.stringify(this.bundle.entry)}, ${index})`);
    } catch (e) {
      errors.push(String((e as Error).message ?? e));
    }
    await flush();
    for (let steps = 0; steps < MAX_STEPS; steps++) {
      const t = this.ev(`__host.step(${SETTLE_LIMIT_MS})`) as number;
      await flush();
      if (t < 0) break;
    }
    for (const e of JSON.parse(this.ev("__sp_errors()") as string) as { message: string }[]) errors.push(e.message);
    const pending = this.ev("__host.pending()") as number;
    const tree = JSON.parse(this.ev(`__sp_tree(${JSON.stringify(id)})`) as string) as Tree | null;
    const prov = JSON.parse(this.ev(`__sp_take_prov(${JSON.stringify(id)})`) as string) as { example: boolean }[];
    if (pending > 0) errors.push(`slide-not-settled: ${pending} timer(s) still pending after ${SETTLE_LIMIT_MS} ms of virtual time`);
    return { id, tree, example: prov.some((p) => p.example), errors, pendingTimers: pending };
  }
}

const TAILWIND_IMPORT = /@import\s+(?:url\()?\s*["'](?:tailwindcss["'/]|@spinagram\/slides\/tailwind\.css)/;
const classesOf = (el: unknown, out: Set<string>): void => {
  if (typeof el !== "object" || el === null) return;
  const e = el as { props?: Record<string, unknown>; children?: unknown[] };
  const c = e.props?.className ?? e.props?.class;
  if (typeof c === "string") for (const t of c.split(/\s+/)) if (t) out.add(t);
  for (const ch of e.children ?? []) classesOf(ch, out);
};
const hashOf = (s: string): string => {
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h * 33) ^ s.charCodeAt(i)) >>> 0;
  return `${h}-${s.length}`;
};

/** Builds the sheets that import tailwindcss with the official generator (the same script the native side runs). */
export async function buildTailwind(session: Session, tailwindJs: string, sheets: string[], trees: unknown[]): Promise<string[]> {
  const candidates = new Set<string>();
  for (const t of trees) classesOf(t, candidates);
  return session.tailwind(tailwindJs, sheets, [...candidates].sort());
}

/** Renders every slide of a bundle with the browser engine plus the slides wasm. */
export async function renderDeck(runtime: string, bundle: Bundle, wasm: SlidesWasm, tailwindJs?: string | null): Promise<SlideOut[]> {
  return (await renderDeckWithCss(runtime, bundle, wasm, tailwindJs)).slides;
}

/** Like {@link renderDeck}, also returning the style sheets the slides were drawn with (Tailwind sheets already built): the DOM fallback uses the same ones. */
export async function renderDeckWithCss(runtime: string, bundle: Bundle, wasm: SlidesWasm, tailwindJs?: string | null): Promise<{ slides: SlideOut[]; css: string[] }> {
  const session = new Session(runtime, bundle);
  const rendered: Rendered[] = [];
  for (let i = 0; i < bundle.config.slides.length; i++) rendered.push(await session.renderSlide(i));
  // Tailwind needs every tree first: its candidates are the classes of the whole deck
  const sheets = bundle.tailwind && tailwindJs ? await buildTailwind(session, tailwindJs, bundle.css, rendered.map((r) => r.tree)) : bundle.css;
  const css = JSON.stringify(sheets);
  const out: SlideOut[] = [];
  for (const r of rendered) {
    if (r.errors.length || !r.tree) {
      out.push({ id: r.id, svg: null, error: r.errors.join("\n") || "the slide rendered nothing", findings: [] });
      continue;
    }
    try {
      const res = JSON.parse(wasm.slidesRender(r.id, JSON.stringify(r.tree), css, r.example, 0)) as { svg: string; findings: SlideOut["findings"] };
      const html = wasm.slidesHtml ? wasm.slidesHtml(r.id, JSON.stringify(r.tree), r.example) : null;
      out.push({ id: r.id, svg: res.svg, html, error: null, findings: res.findings });
    } catch (e) {
      out.push({ id: r.id, svg: null, error: String((e as Error).message ?? e), findings: [] });
    }
  }
  return { slides: out, css: sheets };
}
