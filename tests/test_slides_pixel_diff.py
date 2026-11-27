"""D2: PowerPoint (LibreOffice -> PDF -> PNG) against the SVG preview (Chromium), mean absolute pixel difference per slide.

Opt-in: needs `soffice`, `pdftoppm` and Playwright's Chromium (`png` extra); skipped otherwise. Targets from the spec:
card/text/table slides <= 2.5 %, chart slides <= 3 %. Set SLIDES_DIFF_REPORT=1 to print the numbers.
"""
from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

import pytest

from spinagram import rust, slides
from spinagram.backends.slides_pptx import export_pptx

pytestmark = pytest.mark.skipif(rust.core() is None or not shutil.which("soffice") or not shutil.which("pdftoppm"),
                                reason="needs the Rust core, soffice and pdftoppm")
pytest.importorskip("PIL")
playwright = pytest.importorskip("playwright.sync_api")

DECKS = Path(__file__).resolve().parent.parent / "slide-decks"
TEXT_SLIDES = {"title", "kpis", "table", "dark"}  # card, text and table slides: 2.5 %; chart-like slides: 3 %


def _chromium_png(svg_path: Path, png: Path) -> bool:
    try:
        with playwright.sync_playwright() as p:
            b = p.chromium.launch()
            pg = b.new_page(viewport={"width": 1920, "height": 1080})
            pg.goto(svg_path.as_uri())
            pg.screenshot(path=str(png))
            b.close()
        return True
    except Exception:  # noqa: BLE001 (no browser installed)
        return False


def mean_diff(a_path: Path, b_path: Path) -> float:
    """Mean absolute difference of two images (RGB, 0..1), compared at 1920x1080."""
    from PIL import Image, ImageChops, ImageStat
    a = Image.open(a_path).convert("RGB").resize((1920, 1080))
    b = Image.open(b_path).convert("RGB").resize((1920, 1080))
    return sum(ImageStat.Stat(ImageChops.difference(a, b)).mean) / 3 / 255


def test_mean_diff_is_zero_for_equal_images_and_positive_for_different_ones(tmp_path):
    from PIL import Image
    Image.new("RGB", (40, 40), "white").save(tmp_path / "a.png")
    Image.new("RGB", (40, 40), "white").save(tmp_path / "b.png")
    Image.new("RGB", (40, 40), "black").save(tmp_path / "c.png")
    assert mean_diff(tmp_path / "a.png", tmp_path / "b.png") == 0
    assert mean_diff(tmp_path / "a.png", tmp_path / "c.png") == pytest.approx(1.0)


@pytest.mark.parametrize("deck", ["basic", "tailwind"])
def test_powerpoint_matches_the_preview_within_the_spec_targets(tmp_path, deck):
    ir = slides.build_ir(DECKS / deck)
    pptx = export_pptx(ir, tmp_path / "d.pptx")
    subprocess.run(["soffice", "--headless", "--convert-to", "pdf", "--outdir", str(tmp_path), str(pptx)], check=True, capture_output=True, timeout=180)
    subprocess.run(["pdftoppm", "-png", "-r", "96", "-scale-to-x", "1920", "-scale-to-y", "1080", str(tmp_path / "d.pdf"), str(tmp_path / "pg")], check=True, timeout=120)
    pages = sorted(tmp_path.glob("pg-*.png"))
    assert len(pages) == len(ir["slides"])
    report = []
    for s, page in zip(ir["slides"], pages):
        svg = tmp_path / f"{s['id']}.svg"
        svg.write_text(slides.render_svg(ir, s["id"]), encoding="utf-8")
        png = tmp_path / f"{s['id']}.png"
        if not _chromium_png(svg, png):
            pytest.skip("Chromium (Playwright) is not installed")
        d = mean_diff(png, page)
        limit = 0.025 if s["id"] in TEXT_SLIDES else 0.03
        report.append((s["id"], d, limit))
    if os.environ.get("SLIDES_DIFF_REPORT"):
        for sid, d, limit in report:
            print(f"{deck:8} {sid:8} {d * 100:5.2f} % (limit {limit * 100:.1f} %)")
    bad = [(sid, f"{d * 100:.2f} %") for sid, d, limit in report if d > limit]
    assert not bad, f"over the spec targets: {bad}"
