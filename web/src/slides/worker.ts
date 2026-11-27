// Web Worker for the Slides page: runs the deck (React in this worker's JS engine) and renders it with the slides wasm.
// Build the wasm first: `bash rust/spinagram-wasm/build.sh` writes web/src/wasm-slides.
import init, { slidesHtml, slidesRegisterFont, slidesRender } from "../wasm-slides/spinagram_wasm.js";
import { renderDeckWithCss, type Bundle, type SlideOut } from "./browserRuntime";

export type SlidesRequest = { id: number; runtime: string; bundle: Bundle; tailwind?: string | null; fonts: ArrayBuffer[] };
export type SlidesResponse = { id: number; ok: true; slides: SlideOut[]; css: string[] } | { id: number; ok: false; error: string };

let fontsLoaded = false;
const ready = init();

self.addEventListener("message", async (e: MessageEvent<SlidesRequest>) => {
  const { id, runtime, bundle, tailwind, fonts } = e.data;
  try {
    await ready;
    if (!fontsLoaded) {
      for (const f of fonts) slidesRegisterFont(new Uint8Array(f));
      fontsLoaded = true;
    }
    const { slides, css } = await renderDeckWithCss(runtime, bundle, { slidesRender, slidesHtml }, tailwind);
    (self as unknown as Worker).postMessage({ id, ok: true, slides, css } satisfies SlidesResponse);
  } catch (err) {
    (self as unknown as Worker).postMessage({ id, ok: false, error: err instanceof Error ? err.message : String(err) } satisfies SlidesResponse);
  }
});
