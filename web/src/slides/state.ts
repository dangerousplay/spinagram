// Slides page state: pure reducer over the /api/deck summary and `slide` SSE events (tested with `bun test`).
export type SlideState = { id: string; version: number; error: string | null };
export type DeckState = { title: string; slides: SlideState[]; error: string | null };
export type SlideEvent = { type: "slide"; id: string; version: number; error: string | null };
export type DeckErrorEvent = { type: "deck-error"; message: string };

export const empty: DeckState = { title: "", slides: [], error: null };

export function fromSummary(s: { title: string; error?: string | null; slides: SlideEvent[] }): DeckState {
  return { title: s.title, error: s.error ?? null, slides: s.slides.map(({ id, version, error }) => ({ id, version, error })) };
}

/** Applies one event: a newer version replaces the slide (appended when unknown); older or equal versions are ignored. */
export function apply(state: DeckState, ev: SlideEvent | DeckErrorEvent | { type: string }): DeckState {
  if (ev.type === "deck-error") return { ...state, error: (ev as DeckErrorEvent).message };
  if (ev.type !== "slide") return state;
  const e = ev as SlideEvent;
  const i = state.slides.findIndex((s) => s.id === e.id);
  const next = { id: e.id, version: e.version, error: e.error };
  if (i < 0) return { ...state, error: null, slides: [...state.slides, next] };
  if (e.version <= state.slides[i].version) return state;
  const slides = state.slides.slice();
  slides[i] = next;
  return { ...state, error: null, slides };
}

/** Frame scale: the 1920x1080 slide fits `width` px. */
export const scale = (width: number): number => width / 1920;

export const svgUrl = (s: SlideState): string => `/api/slides/${encodeURIComponent(s.id)}.svg?v=${s.version}`;

/** Inline SVG for the page (so `<title>` tooltips work): the root keeps its viewBox and scales to `width` px. */
export function inlineSvg(svg: string, width: number): string {
  return svg.replace(/^<svg ([^>]*)>/, (_m, attrs: string) => `<svg ${attrs.replace(/\s(width|height)="[^"]*"/g, "")} width="${width}" style="display:block">`);
}

/** Tooltip text of a mark from the `<title>` the renderer writes: series, category and value. */
export function tooltips(svg: string): string[] {
  return [...svg.matchAll(/<title>([^<]*)<\/title>/g)].map((m) => m[1]);
}
