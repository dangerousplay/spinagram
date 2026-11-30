"""The Tailwind example deck against real React + react-dom in Chromium (TW8).

Baseline: the deck's slide components are mounted with react-dom in Chromium with the official Tailwind v4 CSS (the CLI output kept
as a fixture in the generator spike). Measured: the native SVG (rasterised by Chromium) <= 0.5 % mean difference, the PowerPoint
(LibreOffice -> PDF -> PNG) <= 2.5 %. Opt-in: needs bun, Playwright's Chromium, soffice and pdftoppm; skipped otherwise.
Set SLIDES_DIFF_REPORT=1 to print the numbers.
"""
from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

import pytest

from spinagram import rust, slides
from spinagram.backends.slides_pptx import export_pptx

pytestmark = pytest.mark.skipif(
    rust.core() is None or not shutil.which("bun") or not shutil.which("soffice") or not shutil.which("pdftoppm"),
    reason="needs the Rust core, bun, soffice and pdftoppm",
)
pytest.importorskip("PIL")
playwright = pytest.importorskip("playwright.sync_api")

ROOT = Path(__file__).resolve().parent.parent
DECK = ROOT / "slide-decks" / "tailwind"
HARNESS = Path(__file__).resolve().parent / "chromium_baseline"
OFFICIAL = ROOT / "rust" / "spikes" / "tailwind" / "official" / "official-deck.css"
FONTS = ROOT / "rust" / "spinagram-slides" / "tests" / "data" / "fonts"
SVG_LIMIT, PPTX_LIMIT = 0.005, 0.025


def mean_diff(a: Path, b: Path) -> float:
    from PIL import Image, ImageChops, ImageStat
    x = Image.open(a).convert("RGB").resize((1920, 1080))
    y = Image.open(b).convert("RGB").resize((1920, 1080))
    return sum(ImageStat.Stat(ImageChops.difference(x, y)).mean) / 3 / 255


def _baseline_pngs(tmp: Path) -> dict[str, Path]:
    build = HARNESS / ".build"
    shutil.rmtree(build, ignore_errors=True)
    shutil.copytree(DECK, build / "deck", ignore=shutil.ignore_patterns("*.css"))
    shutil.copy(HARNESS / "entry.tsx", build / "entry.tsx")
    # the deck files sit under .build/ inside the harness, so `react` resolves from the harness' node_modules
    out = tmp / "baseline.js"
    subprocess.run(["bun", "build", str(build / "entry.tsx"), "--target=browser", "--define", 'process.env.NODE_ENV="production"', "--outfile", str(out)],
                   check=True, capture_output=True, cwd=HARNESS, timeout=120)
    css = OFFICIAL.read_text() + (
        f"@font-face{{font-family:'Noto Sans';font-weight:400;src:url('{(FONTS / 'NotoSans-Regular.ttf').as_uri()}')}}"
        f"@font-face{{font-family:'Noto Sans';font-weight:700;src:url('{(FONTS / 'NotoSans-Bold.ttf').as_uri()}')}}"
        ":root{--font-sans:'Noto Sans'} html,.font-sans{font-family:'Noto Sans'} html{font-size:24px} body{text-rendering:geometricPrecision}")
    page = tmp / "baseline.html"
    page.write_text(f"<!doctype html><html><head><meta charset='utf-8'><style>{css}</style></head><body><div id='root'></div><script src='{out.name}'></script></body></html>")
    pngs: dict[str, Path] = {}
    with playwright.sync_playwright() as p:
        b = p.chromium.launch()
        pg = b.new_page(viewport={"width": 1920, "height": 1080})
        for sid in ("title", "kpis", "bars", "table", "dark"):
            pg.goto(f"{page.as_uri()}#{sid}")
            pg.reload()
            pg.wait_for_selector("#root > *")
            pg.evaluate("document.fonts.ready")
            pngs[sid] = tmp / f"base-{sid}.png"
            pg.screenshot(path=str(pngs[sid]))
        b.close()
    shutil.rmtree(build, ignore_errors=True)
    return pngs


def _svg_pngs(ir: dict, tmp: Path) -> dict[str, Path]:
    pngs: dict[str, Path] = {}
    with playwright.sync_playwright() as p:
        b = p.chromium.launch()
        pg = b.new_page(viewport={"width": 1920, "height": 1080})
        for s in ir["slides"]:
            svg = tmp / f"{s['id']}.svg"
            svg.write_text(slides.render_svg(ir, s["id"]), encoding="utf-8")
            pg.goto(svg.as_uri())
            pngs[s["id"]] = tmp / f"svg-{s['id']}.png"
            pg.screenshot(path=str(pngs[s["id"]]))
        b.close()
    return pngs


def _pptx_pngs(ir: dict, tmp: Path) -> list[Path]:
    pptx = export_pptx(ir, tmp / "d.pptx")
    subprocess.run(["soffice", "--headless", "--convert-to", "pdf", "--outdir", str(tmp), str(pptx)], check=True, capture_output=True, timeout=180)
    subprocess.run(["pdftoppm", "-png", "-r", "96", "-scale-to-x", "1920", "-scale-to-y", "1080", str(tmp / "d.pdf"), str(tmp / "pg")], check=True, timeout=120)
    return sorted(tmp.glob("pg-*.png"))


def test_the_tailwind_deck_matches_react_in_chromium(tmp_path):
    ir = slides.build_ir(DECK)
    assert slides.errors(ir) == []
    base = _baseline_pngs(tmp_path)
    svg = _svg_pngs(ir, tmp_path)
    pages = _pptx_pngs(ir, tmp_path)
    assert len(pages) == len(ir["slides"])
    rows = []
    for s, page in zip(ir["slides"], pages):
        rows.append((s["id"], mean_diff(base[s["id"]], svg[s["id"]]), mean_diff(base[s["id"]], page)))
    if os.environ.get("SLIDES_DIFF_REPORT"):
        for sid, a, b in rows:
            print(f"{sid:6} native SVG {a * 100:5.2f} % (limit {SVG_LIMIT * 100:.1f})   PPTX {b * 100:5.2f} % (limit {PPTX_LIMIT * 100:.1f})")
    assert not [(sid, f"{a * 100:.2f} %") for sid, a, _ in rows if a > SVG_LIMIT], "native SVG over the limit"
    assert not [(sid, f"{b * 100:.2f} %") for sid, _, b in rows if b > PPTX_LIMIT], "PPTX over the limit"
