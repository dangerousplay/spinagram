// @spinagram/slides: the slide component library and the data accessors (design §4.10).
// Compiled by the same oxc pipeline as the deck and linked as the module "@spinagram/slides".
import type { ReactNode } from "react";

declare const __sp_data: Record<string, any>;
declare const __sp_current: string;

type Source = { kind: "facts" | "csv" | "json"; path: string; example?: boolean };
type SlideDef = { id: string; component: (props: any) => any; notes?: string; props?: Record<string, unknown> };
export type Deck = { title?: string; theme?: string; data?: Record<string, Source>; slides: SlideDef[] };

export const defineDeck = (deck: Deck): Deck => deck;

const prov: any[] = ((globalThis as any).__sp_prov = (globalThis as any).__sp_prov || []);
const record = (source: string, kind: string, id: string, value: string, example: boolean) => {
  prov.push({ slide: (globalThis as any).__sp_current, source, kind, id, value, example: !!example });
};
const missing = (what: string, id: string) => {
  throw new Error(`data-missing: ${what} \`${id}\` is not in any declared source`);
};

/** Formatted value of a fact; `fact.raw(id)` returns the number. Missing id fails the build. */
export function fact(id: string): string {
  for (const [name, src] of Object.entries(__sp_data || {})) {
    if (src.kind === "facts" && Object.prototype.hasOwnProperty.call(src.facts, id)) {
      const f = src.facts[id];
      record(name, "facts", id, f.text, src.example);
      return f.text;
    }
  }
  return missing("fact", id);
}
fact.raw = (id: string): number | string => {
  fact(id);
  for (const src of Object.values(__sp_data || {})) if (src.kind === "facts" && src.facts[id]) return src.facts[id].value;
  return missing("fact", id);
};

/** Replaces every `{{fact_id}}` of a text with the formatted fact (provenance is recorded per use; a missing id fails the build). */
export function tpl(text: string): string {
  return text.replace(/\{\{\s*([A-Za-z_][\w.]*)\s*\}\}/g, (_m, id: string) => fact(id));
}

/** Rows of a CSV source (numeric cells are numbers). */
export function csv(name: string): Record<string, number | string>[] {
  const src = (__sp_data || {})[name];
  if (!src || src.kind !== "csv") return missing("csv source", name);
  record(name, "csv", name, `${src.rows.length} rows`, src.example);
  return src.rows;
}

/** Value of a JSON source. */
export function json<T = unknown>(name: string): T {
  const src = (__sp_data || {})[name];
  if (!src || src.kind !== "json") return missing("json source", name);
  record(name, "json", name, "json", src.example);
  return src.value as T;
}

type P = { children?: ReactNode; id?: string; className?: string; style?: Record<string, string | number> };
const cls = (base: string, extra?: string) => (extra ? `${base} ${extra}` : base);

/** The slide root: 1920x1080, theme background. */
export const Frame = ({ children, className, style }: P) => (
  <div className={cls("sp-frame", className)} style={style}>{children}</div>
);
export const Title = ({ children, className }: P) => <h1 className={cls("sp-title", className)}>{children}</h1>;
export const Text = ({ children, className }: P) => <p className={cls("sp-text", className)}>{children}</p>;
export const Row = ({ children, className, style }: P) => <div className={cls("sp-row", className)} style={style}>{children}</div>;
export const Card = ({ children, className, style }: P) => <div className={cls("sp-card", className)} style={style}>{children}</div>;
/** A bulleted list; the exporter turns each item into a paragraph with a native bullet. */
export const List = ({ items }: { items: ReactNode[] }) => (
  <ul className="sp-list">{items.map((it, i) => <li key={`i${i}`}>{it}</li>)}</ul>
);
export const Tag = ({ children }: P) => <span className="sp-tag">{children}</span>;

/** A KPI: label, big value, optional delta line. */
export const Stat = ({ label, value, delta, id }: { label: string; value: ReactNode; delta?: ReactNode; id?: string }) => (
  <Card>
    <div className="sp-stat-label">{label}</div>
    <div className="sp-stat-value">{value}</div>
    {delta ? <div className="sp-stat-delta">{delta}</div> : null}
  </Card>
);

/** A native table: columns are header labels, rows are arrays of cells. */
export const Table = ({ columns, rows, numeric }: { columns: string[]; rows: (string | number)[][]; numeric?: number[] }) => (
  <table className="sp-table">
    <tr>{columns.map((c, i) => <th key={`h${i}`} className={numeric?.includes(i) ? "n" : undefined}>{c}</th>)}</tr>
    {rows.map((r, ri) => (
      <tr key={`r${ri}`}>{r.map((c, i) => <td key={`c${i}`} className={numeric?.includes(i) ? "n" : undefined}>{c}</td>)}</tr>
    ))}
  </table>
);

/** A chart: declare it once; the preview draws it and PowerPoint gets a native, data-editable chart. */
export type ChartSpec = {
  type: "column" | "bar" | "stacked" | "line" | "area" | "waterfall" | "doughnut" | "ring" | "bullet" | "heatmap";
  categories: string[];
  series: { name: string; values: number[]; slot?: number }[];
  reference?: { value: number; label: string };
  bands?: { from: number; to: number; label: string }[];
  events?: { category: number; label: string }[];
  highlight?: number;
  forecastFrom?: number;
  valueLabels?: boolean;
  endLabels?: boolean;
  legend?: boolean;
  centerLabel?: string;
  value?: number;
  max?: number;
  target?: number;
  ranges?: number[];
  totals?: number[];
};
export const Chart = ({ spec, width, height, id }: { spec: ChartSpec; width: number; height: number; id?: string }) => (
  <div id={id} data-sp-kind="chart" data-sp-chart={JSON.stringify(spec)} style={{ width, height }} />
);

/** A spinagram diagram (YAML or Python spec in the deck folder), drawn into this box without its page chrome (the slide owns title and source):
 * native shapes and bound connectors in PowerPoint. Without `width`/`height` it fills the space left in the frame; it is scaled to fit, aspect kept. */
export const Diagram = ({ src, width, height, id }: { src: string; width?: number; height?: number; id?: string }) => (
  <div id={id} data-sp-kind="diagram" data-src={src} style={width || height ? { width, height } : { flex: 1, minHeight: 0, width: "100%", marginTop: 24 }} />
);

type Tone = "accent" | "positive" | "warning" | "muted";

/** A full-width highlighted message bar. */
export const Banner = ({ children, tone = "accent" }: { children?: ReactNode; tone?: Tone }) => <div className={`sp-banner sp-tone-${tone}`}>{children}</div>;

/** A small filled pill. */
export const Badge = ({ children, tone = "accent" }: { children?: ReactNode; tone?: Tone }) => <span className={`sp-badge sp-tone-${tone}`}>{children}</span>;

/** A labelled progress bar; `value` is 0..100. Track and fill are plain rounded boxes, so both export as native shapes. */
export const Progress = ({ label, value }: { label: string; value: number }) => {
  const v = Math.max(0, Math.min(100, value));
  return (
    <div className="sp-progress">
      <div className="sp-progress-head"><span>{label}</span><span className="sp-progress-value">{`${v}%`}</span></div>
      <div className="sp-progress-track"><div className="sp-progress-fill" style={{ width: `${v}%` }} /></div>
    </div>
  );
};

/** A horizontal timeline: a rule with a dot, a date and a label per event. */
export const Timeline = ({ events }: { events: { date: string; label: string }[] }) => (
  <div className="sp-timeline">
    <div className="sp-timeline-rule" />
    {events.map((e, i) => (
      <div key={`e${i}`} className="sp-timeline-item">
        <div className="sp-timeline-dot" />
        <div className="sp-timeline-date">{e.date}</div>
        <div className="sp-timeline-label">{e.label}</div>
      </div>
    ))}
  </div>
);

/** Process steps joined by chevrons (text glyphs, so they stay editable text in PowerPoint). */
export const Chevron = ({ steps }: { steps: string[] }) => (
  <div className="sp-chevrons">
    {steps.flatMap((s, i) => [
      <div key={`s${i}`} className="sp-step">{s}</div>,
      i < steps.length - 1 ? <div key={`c${i}`} className="sp-chevron">{"\u203A"}</div> : null,
    ])}
  </div>
);

/** A content block with a coloured rail on its left edge. */
export const Rail = ({ title, children, tone = "accent" }: { title: string; children?: ReactNode; tone?: Tone }) => (
  <div className="sp-rail">
    <div className={`sp-rail-bar sp-bg-${tone}`} />
    <div className="sp-rail-body"><div className="sp-rail-title">{title}</div><div className="sp-rail-text">{children}</div></div>
  </div>
);

/** An icon from the shared icon packs (`pack:name`, same resolver as diagrams); a picture (SVG + PNG fallback) in PowerPoint. */
export const Icon = ({ name, size = 64, tone = "auto", id }: { name: string; size?: number; tone?: "light" | "dark" | "auto"; id?: string }) => (
  <div id={id} data-sp-kind="icon" data-icon={name} data-tone={tone} style={{ width: size, height: size }} />
);
