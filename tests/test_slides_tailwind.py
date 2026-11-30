"""Tailwind decks end to end (TW): the example deck is clean, tables keep header rows and row rules, rich cells keep their content."""
from __future__ import annotations

from pathlib import Path

import pytest

from spinagram import rust, slides

pytest.importorskip("pptx")
from pptx import Presentation  # noqa: E402
from pptx.util import Emu  # noqa: E402

from spinagram.backends.slides_pptx import export_pptx  # noqa: E402

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
DECK_DIR = Path(__file__).resolve().parent.parent / "slide-decks" / "tailwind"

RICH = """import { defineDeck } from "@spinagram/slides";
import "@spinagram/slides/tailwind.css";
import A from "./a";
export default defineDeck({ slides: [{ id: "a", component: A }] });
"""
RICH_SLIDE = """export default () => <table id="t" className="w-full border-collapse text-2xl">
  <thead><tr className="border-b-2 border-slate-900"><th className="px-4 py-2 text-left">Service</th><th className="px-4 py-2 text-left">Status</th></tr></thead>
  <tbody>
    <tr className="border-b border-slate-200"><td className="px-4 py-2">Billing</td><td className="px-4 py-2"><span className="inline-block rounded-full bg-emerald-700 px-3 py-1 text-white">Healthy</span></td></tr>
    <tr className="border-b border-slate-200"><td className="px-4 py-2">Search</td><td className="px-4 py-2">Degraded</td></tr>
  </tbody></table>;
"""


def _pptx(ir, tmp_path):
    return Presentation(str(export_pptx(ir, tmp_path / "o.pptx")))


def test_the_tailwind_example_deck_checks_clean():
    ir = slides.build_ir(DECK_DIR)
    assert slides.errors(ir) == []
    assert [s["id"] for s in ir["slides"]] == ["title", "kpis", "bars", "table", "dark"]


def test_pptx_table_keeps_the_header_row_and_the_row_rules(tmp_path):
    ir = slides.build_ir(DECK_DIR)
    prs = _pptx(ir, tmp_path)
    table = next(sh for sh in prs.slides[3].shapes if sh.has_table).table
    assert [c.text for c in table.rows[0].cells] == ["Region", "Lead time", "Deploys", "Failure rate"]
    assert len(table.rows) == 5
    xml = table.cell(0, 0)._tc.xml  # noqa: SLF001
    assert "<a:lnB w=" in xml and "a:noFill" not in xml.split("<a:lnB")[1].split("</a:lnB>")[0], "header baseline"
    assert "0F172B" in xml.upper().replace("-", "")


def test_pptx_rich_cell_content_is_drawn_over_the_table(tmp_path):
    d = tmp_path / "deck"
    d.mkdir()
    (d / "deck.tsx").write_text(RICH)
    (d / "a.tsx").write_text(RICH_SLIDE)
    ir = slides.build_ir(d)
    assert slides.errors(ir) == []
    prs = _pptx(ir, tmp_path)
    names = {sh.name: sh for sh in prs.slides[0].shapes}
    badge = next((sh for n, sh in names.items() if n.endswith("span[0]")), None)
    assert badge is not None, list(names)
    assert Emu(badge.width).pt > 0
    texts = [sh.text_frame.text for sh in prs.slides[0].shapes if sh.has_text_frame]
    assert "Healthy" in texts


def test_pptx_table_header_alignment_follows_the_column(tmp_path):
    """V-18: a centred `th`, a left column and a right column keep their alignment in the PowerPoint table."""
    d = tmp_path / "deck"
    d.mkdir()
    (d / "deck.tsx").write_text(RICH)
    (d / "a.tsx").write_text("""export default () => <table id="t" className="w-full text-2xl">
  <thead><tr><th className="px-6 py-4 text-left">Left</th><th className="px-6 py-4">Centre</th><th className="px-6 py-4 text-right">Right</th></tr></thead>
  <tbody><tr><td className="px-6 py-4 text-left">a</td><td className="px-6 py-4 text-center">b</td><td className="px-6 py-4 text-right">c</td></tr></tbody></table>;
""")
    prs = _pptx(slides.build_ir(d), tmp_path)
    t = next(sh for sh in prs.slides[0].shapes if sh.has_table).table
    algn = lambda r, c: t.cell(r, c).text_frame.paragraphs[0].alignment  # noqa: E731
    from pptx.enum.text import PP_ALIGN
    assert [algn(0, c) for c in range(3)] == [PP_ALIGN.LEFT, PP_ALIGN.CENTER, PP_ALIGN.RIGHT]
    assert [algn(1, c) for c in range(3)] == [PP_ALIGN.LEFT, PP_ALIGN.CENTER, PP_ALIGN.RIGHT]
