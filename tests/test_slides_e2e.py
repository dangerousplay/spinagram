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
    assert "8 slide(s) rendered, 0 error(s)" in capsys.readouterr().out
    out = tmp_path / "example.pptx"
    assert main(["deck", "build", str(EXAMPLE), "-f", "pptx", "-o", str(out)]) == 0
    prs = pptx.Presentation(out)
    assert len(prs.slides) == 8
    shapes = [s for sl in prs.slides for s in sl.shapes]
    assert not [s for s in shapes if s.shape_type == 13], "no pictures: everything is native"
    assert any(s.has_table for s in shapes) and sum(1 for s in shapes if s.has_chart) == 8
    texts = " ".join(s.text_frame.text for s in shapes if s.has_text_frame)
    assert "Deploys per week by quarter" in texts and "EXAMPLE" in texts and "avg 288" in texts
    notes = [sl.notes_slide.notes_text_frame.text for sl in prs.slides]
    assert "Quarter 6 is the highest on record." in notes[2] and "facts `lead_time`" in notes[1]
    svg_dir = tmp_path / "svg"
    assert main(["deck", "build", str(EXAMPLE), "-f", "svg", "-o", str(svg_dir)]) == 0
    assert sorted(p.name for p in svg_dir.glob("*.svg")) == ["chart.svg", "compare.svg", "components.svg", "flow.svg", "kpis.svg", "parts.svg", "title.svg", "trends.svg"]


def test_example_has_no_organisation_specific_content():
    text = " ".join(p.read_text() for p in EXAMPLE.rglob("*") if p.is_file())
    assert "Example Co" in text


def test_value_labels_stay_clear_of_the_average_line(tmp_path):
    from spinagram import slides
    ir = slides.build_ir(EXAMPLE)
    assert [f for f in ir["findings"] if f["rule"] == "text-on-line"] == []
    chart = next(n for n in ir["slides"][2]["nodes"] if n["kind"]["type"] == "chart")
    inside = [b["label"] for b in chart["data"]["layout"]["series"][0]["bars"] if b["label_inside"]]
    assert inside == ["280", "260"]
    from spinagram.backends.slides_pptx import export_pptx
    export_pptx(ir, tmp_path / "e.pptx")


def test_every_chart_type_is_native_or_native_shapes_and_keeps_its_annotations(tmp_path):
    from spinagram import slides
    from spinagram.backends.slides_pptx import export_pptx
    prs = pptx.Presentation(export_pptx(slides.build_ir(EXAMPLE), tmp_path / "t.pptx"))
    kinds = {}
    for sl in prs.slides:
        for s in sl.shapes:
            if s.has_chart:
                xml = s.chart._chartSpace.xml  # noqa: SLF001
                for tag in ("barChart", "lineChart", "areaChart", "doughnutChart"):
                    if f"<c:{tag}" in xml:
                        kinds.setdefault(tag, []).append(s.chart)
    assert {k: len(v) for k, v in kinds.items()} == {"barChart": 5, "lineChart": 1, "doughnutChart": 2}
    names = " ".join(s.name for sl in prs.slides for s in sl.shapes)
    for needle in ("#band0", "#event0", "#end0", "#center", "#cell0", "#target", "#reference"):
        assert needle in names, needle
    stacked = [c for c in kinds["barChart"] if "stacked" in c._chartSpace.xml]  # noqa: SLF001
    assert len(stacked) == 2, "stacked columns and the waterfall (stacked with an invisible base)"
    waterfall = next(c for c in stacked if c.plots[0].series[0].name == "base")
    assert list(waterfall.plots[0].series[0].values) == [0, 100, 118, 118, 0]


def _example_pptx(tmp_path):
    from spinagram import slides
    from spinagram.backends.slides_pptx import export_pptx
    return pptx.Presentation(export_pptx(slides.build_ir(EXAMPLE), tmp_path / "v.pptx"))


def test_doughnut_slice_values_are_data_labels_in_the_pptx(tmp_path):
    """V-04: the 70 / 33 / 18 values of the doughnut must show in PowerPoint, not only in the SVG."""
    prs = _example_pptx(tmp_path)
    ch = next(s.chart for s in prs.slides[4].shapes if s.has_chart and "<c:doughnutChart" in s.chart._chartSpace.xml)  # noqa: SLF001
    xml = ch._chartSpace.xml  # noqa: SLF001
    assert 'c:showVal val="1"' in xml and 'c:showCatName val="0"' in xml
    assert list(ch.plots[0].series[0].values) == [70, 33, 18]


def test_bullet_ranges_are_a_native_chart_and_the_thin_measure_a_native_shape_on_top(tmp_path):
    """V-05: the qualitative ranges stay visible; the measure bars are native shapes aligned to the plot, thinner than the bands."""
    from spinagram import slides
    ir = slides.build_ir(EXAMPLE)
    prs = _example_pptx(tmp_path)
    ch = next(s.chart for s in prs.slides[5].shapes if s.has_chart and "range 300" in s.chart._chartSpace.xml)  # noqa: SLF001
    assert [s.name for s in ch.plots[0].series] == ["range 300", "range 225", "range 150"]
    node = next(n for n in ir["slides"][5]["nodes"] if n["kind"]["type"] == "chart" and n["data"]["layout"]["kind"] == "bullet")
    lay = node["data"]["layout"]
    shapes = {s.name: s for s in prs.slides[5].shapes}
    for b in lay["series"][1]["bars"]:
        shp = shapes[f"{node['id']}#measure{b['index']}"]
        assert abs(shp.left - b["rect"]["x"] * 6350) <= 2 * 6350 and abs(shp.width - b["rect"]["w"] * 6350) <= 2 * 6350
        band = lay["series"][0]["bars"][0]["rect"]["h"]
        assert shp.height < 0.5 * band * 6350, "the measure is visibly narrower than the ranges"


def test_waterfall_labels_sit_above_the_steps_and_legends_are_left_aligned(tmp_path):
    """V-06: value labels as native text above each step; the legend is pinned to the plot's left edge like the preview."""
    prs = _example_pptx(tmp_path)
    names = [s.name for s in prs.slides[4].shapes]
    assert sum(1 for n in names if "#label" in n) == 5
    from spinagram import slides
    ir = slides.build_ir(EXAMPLE)
    wf = next(n for n in ir["slides"][4]["nodes"] if n["kind"]["type"] == "chart" and n["data"]["layout"]["kind"] == "waterfall")
    lay = wf["data"]["layout"]
    box = next(s for s in prs.slides[4].shapes if s.name == f"{wf['id']}#label1")
    assert box.top < lay["series"][0]["bars"][1]["rect"]["y"] * 6350, "label sits above its step"
    trends = next(s.chart for s in prs.slides[3].shapes if s.has_chart and "<c:lineChart" in s.chart._chartSpace.xml)  # noqa: SLF001
    ml = trends._chartSpace.xpath(".//c:legend/c:layout/c:manualLayout")  # noqa: SLF001
    assert ml and float(ml[0].xpath("c:x/@val")[0]) > 0


def test_component_vocabulary_exports_as_native_shapes_and_text(tmp_path):
    prs = _example_pptx(tmp_path)
    sl = prs.slides[7]
    texts = " ".join(s.text_frame.text for s in sl.shapes if s.has_text_frame)
    for needle in ("Delivery speed improved", "Plan", "Ship", "Kick-off", "Migration", "72%", "Why it matters", "Draft"):
        assert needle in texts, needle
    assert not [s for s in sl.shapes if s.shape_type == 13], "no pictures"
    assert sum(1 for s in sl.shapes if s.shape_type == 1) >= 8, "boxes, bars and dots are autoshapes"
