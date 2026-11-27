"""M1 acceptance (design T18): the example deck checks clean and exports native text, a table and a chart."""
from __future__ import annotations

from pathlib import Path

import pytest

from spinagram import rust
from spinagram.cli import main

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pptx = pytest.importorskip("pptx")

EXAMPLE = Path(__file__).resolve().parent.parent / "slide-decks" / "basic"


def test_example_deck_checks_clean_and_builds_svg_and_pptx(tmp_path, capsys):
    assert main(["deck", "check", str(EXAMPLE)]) == 0
    assert "3 slide(s) rendered, 0 error(s)" in capsys.readouterr().out
    out = tmp_path / "example.pptx"
    assert main(["deck", "build", str(EXAMPLE), "-f", "pptx", "-o", str(out)]) == 0
    prs = pptx.Presentation(out)
    assert len(prs.slides) == 3
    shapes = [s for sl in prs.slides for s in sl.shapes]
    assert not [s for s in shapes if s.shape_type == 13], "no pictures: everything is native"
    assert any(s.has_table for s in shapes) and sum(1 for s in shapes if s.has_chart) == 1
    texts = " ".join(s.text_frame.text for s in shapes if s.has_text_frame)
    assert "Deploys per week by quarter" in texts and "EXAMPLE" in texts and "avg 288" in texts
    notes = [sl.notes_slide.notes_text_frame.text for sl in prs.slides]
    assert "Quarter 6 is the highest on record." in notes[2] and "facts `lead_time`" in notes[1]
    svg_dir = tmp_path / "svg"
    assert main(["deck", "build", str(EXAMPLE), "-f", "svg", "-o", str(svg_dir)]) == 0
    assert sorted(p.name for p in svg_dir.glob("*.svg")) == ["chart.svg", "kpis.svg", "title.svg"]


def test_example_has_no_organisation_specific_content():
    text = " ".join(p.read_text() for p in EXAMPLE.rglob("*") if p.is_file())
    assert "Example Co" in text


def test_value_labels_stay_clear_of_the_average_line(tmp_path):
    from spinagram import slides
    ir = slides.build_ir(EXAMPLE)
    assert [f for f in ir["findings"] if f["rule"] == "text-on-line"] == []
    chart = next(n for n in ir["slides"][2]["nodes"] if n["kind"]["type"] == "chart")
    inside = [b["label"] for b in chart["data"]["layout"]["bars"] if b["label_inside"]]
    assert inside == ["280", "260"]
    from spinagram.backends.slides_pptx import export_pptx
    export_pptx(ir, tmp_path / "e.pptx")
