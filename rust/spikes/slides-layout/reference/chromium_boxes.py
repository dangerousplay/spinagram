"""Reference boxes: render each slide in headless Chromium and dump per data-id boxes + line counts."""
import json, pathlib, sys, time
from playwright.sync_api import sync_playwright

root = pathlib.Path(__file__).resolve().parent.parent
JS = """() => [...document.querySelectorAll('[data-id]')].map(e => {
  const r = e.getBoundingClientRect();
  let lines = null;
  if (e.children.length === 0 && e.textContent.trim()) {
    const rg = document.createRange(); rg.selectNodeContents(e);
    lines = new Set([...rg.getClientRects()].map(q => Math.round(q.top))).size;
  }
  return {id: e.dataset.id, tag: e.tagName.toLowerCase(), x: r.x, y: r.y, w: r.width, h: r.height, lines, text: lines === null ? null : e.textContent};
})"""
with sync_playwright() as p:
    b = p.chromium.launch()
    pg = b.new_page(viewport={"width": 1920, "height": 1080})
    for s in ("s1", "s2", "s3"):
        pg.goto((root / "slides" / f"{s}.html").as_uri())
        pg.wait_for_timeout(200)
        t0 = time.perf_counter()
        pg.goto((root / "slides" / f"{s}.html").as_uri())
        boxes = pg.evaluate(JS)
        dt = (time.perf_counter() - t0) * 1000
        (root / "reference" / f"{s}.boxes.json").write_text(json.dumps(boxes, indent=1))
        pg.screenshot(path=str(root / "reference" / f"{s}.png"))
        print(s, len(boxes), f"load+measure {dt:.0f} ms")
    b.close()
