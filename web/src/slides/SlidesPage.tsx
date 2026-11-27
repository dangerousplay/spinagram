import { useEffect, useRef, useState } from "react";
import { apply, empty, fromSummary, svgUrl, type DeckState } from "./state";

/** `spinagram deck serve`: every slide at 1920x1080 scaled to the window, updated by `slide` events. */
export default function SlidesPage({ initial }: { initial: DeckState }) {
  const [deck, setDeck] = useState<DeckState>(initial);
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(960);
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
      {deck.error && <pre style={{ background: "#fdecea", color: "#8a1c12", padding: 12, whiteSpace: "pre-wrap" }}>{deck.error}</pre>}
      {deck.slides.map((s) => (
        <section key={s.id} id={s.id} style={{ margin: "0 auto 24px", width }}>
          <div style={{ fontSize: 12, color: "#52606d", marginBottom: 4 }}>{s.id}</div>
          <div style={{ position: "relative", width, height: (width * 9) / 16, background: "#fff", boxShadow: "0 1px 4px rgba(0,0,0,.2)" }}>
            <img src={svgUrl(s)} alt={s.id} width={width} height={(width * 9) / 16} style={{ display: "block", opacity: s.error ? 0.35 : 1 }} />
            {s.error && (
              <pre style={{ position: "absolute", inset: 0, margin: 0, padding: 16, color: "#8a1c12", whiteSpace: "pre-wrap", overflow: "auto", font: "13px ui-monospace, monospace" }}>{s.error}</pre>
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
