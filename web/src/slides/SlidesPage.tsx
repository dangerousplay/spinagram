import { useEffect, useRef, useState } from "react";
import { apply, empty, fromSummary, inlineSvg, svgUrl, type DeckState } from "./state";
import type { SlideOut } from "./browserRuntime";
import type { SlidesRequest, SlidesResponse } from "./worker";

/** One slide as inline SVG (so the browser shows each mark's `<title>` as a tooltip). */
function SlideSvg({ url, svg, width, dim }: { url: string; svg: string | null; width: number; dim: boolean }) {
  const [text, setText] = useState<string | null>(svg);
  useEffect(() => {
    if (svg) {
      setText(svg);
      return;
    }
    let dead = false;
    fetch(url).then((r) => (r.ok ? r.text() : null)).then((t) => !dead && t && setText(t));
    return () => {
      dead = true;
    };
  }, [url, svg]);
  return <div style={{ opacity: dim ? 0.35 : 1 }} dangerouslySetInnerHTML={{ __html: text ? inlineSvg(text, width) : "" }} />;
}

/** `spinagram deck serve`: every slide at 1920x1080 scaled to the window, updated by `slide` events. */
export default function SlidesPage({ initial }: { initial: DeckState }) {
  const [deck, setDeck] = useState<DeckState>(initial);
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(960);
  // "server": the server renders SVG; "browser": React runs in a Web Worker and the slides wasm renders (preview = export)
  const [engine, setEngine] = useState<"server" | "browser" | "dom">("server");
  const [local, setLocal] = useState<Record<string, SlideOut>>({});
  const [mode, setMode] = useState("light");
  const [css, setCss] = useState<string[]>([]);
  const worker = useRef<Worker | null>(null);
  const job = useRef(0);
  useEffect(() => {
    if (engine === "server") return;
    let dead = false;
    const run = async () => {
      const [bundle, runtime, f0, f1] = await Promise.all([
        fetch("/api/deck/bundle").then((r) => r.json()),
        fetch("/api/deck/runtime.js").then((r) => r.text()),
        fetch("/api/deck/fonts/0").then((r) => r.arrayBuffer()),
        fetch("/api/deck/fonts/1").then((r) => r.arrayBuffer()),
      ]);
      if (dead || bundle.error) return;
      const tailwind = bundle.tailwind ? await fetch("/api/deck/tailwind.js").then((r) => r.text()) : null;
      setCss(bundle.css);
      worker.current ??= new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
      const id = ++job.current;
      const w = worker.current;
      w.onmessage = (e: MessageEvent<SlidesResponse>) => {
        if (dead || e.data.id !== id) return;
        if (e.data.ok) {
          setLocal(Object.fromEntries(e.data.slides.map((s) => [s.id, s])));
          setCss(e.data.css); // the sheets the slides were drawn with, Tailwind already built: the DOM fallback shows the same page
        }
      };
      w.postMessage({ id, runtime, bundle, tailwind, fonts: [f0, f1] } satisfies SlidesRequest);
    };
    void run();
    return () => {
      dead = true;
    };
  }, [engine, deck]);
  useEffect(() => {
    const es = new EventSource("/api/events");
    es.onmessage = (m) => setDeck((d) => apply(d, JSON.parse(m.data)));
    return () => es.close();
  }, []);
  useEffect(() => {
    const fit = () => setWidth(Math.min(1400, (box.current?.clientWidth ?? 960) - 32));
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);
  return (
    <div ref={box} style={{ fontFamily: "system-ui", padding: 16, background: "#f1f3f5", minHeight: "100vh" }}>
      <h1 style={{ fontSize: 18, margin: "0 0 12px" }}>{deck.title || "Slides"}</h1>
      <label style={{ fontSize: 12, display: "block", marginBottom: 8 }}>
        Render in{" "}
        <select value={engine} onChange={(e) => setEngine(e.target.value as "server" | "browser" | "dom")}>
          <option value="server">server (native)</option>
          <option value="browser">browser (WASM)</option>
          <option value="dom">browser DOM (fallback, for comparison)</option>
        </select>
      </label>
      <label style={{ fontSize: 12, display: "block", marginBottom: 8 }}>
        Colours{" "}
        <select
          value={mode}
          onChange={(e) => {
            setMode(e.target.value);
            void fetch("/api/deck/mode", { method: "PUT", headers: { "X-Spinagram": "1", "Content-Type": "application/json" }, body: JSON.stringify({ mode: e.target.value }) });
          }}
        >
          <option value="light">light</option>
          <option value="dark">dark</option>
        </select>
      </label>
      {deck.error && <pre style={{ background: "#fdecea", color: "#8a1c12", padding: 12, whiteSpace: "pre-wrap" }}>{deck.error}</pre>}
      {deck.slides.map((s) => (
        <section key={s.id} id={s.id} style={{ margin: "0 auto 24px", width }}>
          <div style={{ fontSize: 12, color: "#52606d", marginBottom: 4 }}>{s.id}</div>
          <div style={{ position: "relative", width, height: (width * 9) / 16, background: "#fff", boxShadow: "0 1px 4px rgba(0,0,0,.2)" }}>
            {engine === "dom" && local[s.id]?.html ? (
              <iframe
                title={s.id}
                sandbox=""
                width={1920}
                height={1080}
                style={{ border: 0, transformOrigin: "0 0", transform: `scale(${width / 1920})` }}
                srcDoc={(local[s.id].html as string).replace("</head>", `<style>${css.join("\n")}</style></head>`)}
              />
            ) : (
            <SlideSvg
              url={svgUrl(s)}
              svg={engine !== "server" ? (local[s.id]?.svg ?? null) : null}
              width={width}
              dim={Boolean(s.error || local[s.id]?.error)}
            />
            )}
            {(engine !== "server" ? local[s.id]?.error : s.error) && (
              <pre style={{ position: "absolute", inset: 0, margin: 0, padding: 16, color: "#8a1c12", whiteSpace: "pre-wrap", overflow: "auto", font: "13px ui-monospace, monospace" }}>{engine !== "server" ? local[s.id]?.error : s.error}</pre>
            )}
          </div>
        </section>
      ))}
    </div>
  );
}

/** Loads /api/deck; resolves to null when the server is the diagram UI (the endpoint does not exist). */
export async function loadDeck(): Promise<DeckState | null> {
  try {
    const r = await fetch("/api/deck");
    if (!r.ok) return null;
    return fromSummary(await r.json());
  } catch {
    return null;
  }
}
export { empty };
