"""Slides to PowerPoint (design T11/T12): native shapes, text runs and tables; no pictures; unsupported CSS fails."""
from __future__ import annotations

import json

import pytest

from spinagram import rust, slides

pytest.importorskip("pptx")
from pptx import Presentation  # noqa: E402
from pptx.util import Emu  # noqa: E402

from pptx.oxml.ns import qn  # noqa: E402
from spinagram.backends.slides_pptx import PX, SlideExportError, SlideXml, export_pptx  # noqa: E402

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")

DECK = """import { defineDeck } from "@spinagram/slides";
import A from "./slides/a";
export default defineDeck({ title: "Example Co", data: { facts: { kind: "facts", path: "facts.json", example: true } },
  slides: [{ id: "a", component: A, notes: "Say hello" }] });
"""
SLIDE = """import { Frame, Title, Text, Row, Stat, Table, fact } from "@spinagram/slides";
export default () => <Frame>
  <Title>Quarterly review</Title>
  <Text>A paragraph long enough that the layout engine has to wrap it onto at least two lines inside the frame width.</Text>
  <Row><Stat label="Lead time" value={fact("lead_time")} delta="-18%" /><Stat label="Deploys" value="312" /></Row>
  <Table columns={["Region", "Days"]} rows={[["North", "3.8"], ["South", "4.9"]]} numeric={[1]} />
</Frame>;
"""
FACTS = {"facts": [{"id": "lead_time", "label": "Lead time", "format": "float", "decimals": 1, "value": 4.2}]}


@pytest.fixture
def ir(tmp_path):
    (tmp_path / "deck.tsx").write_text(DECK)
    (tmp_path / "slides").mkdir()
    (tmp_path / "slides" / "a.tsx").write_text(SLIDE)
    (tmp_path / "facts.json").write_text(json.dumps(FACTS))
    out = slides.build_ir(tmp_path)
    assert out["findings"] == []
    return out


def _shapes(prs):
    return list(prs.slides[0].shapes)


def test_every_text_card_and_table_is_native_and_no_pictures(ir, tmp_path):
    path = export_pptx(ir, tmp_path / "d.pptx")
    prs = Presentation(path)
    assert (prs.slide_width, prs.slide_height) == (Emu(1920 * PX), Emu(1080 * PX))
    kinds = [s.shape_type for s in _shapes(prs)]
    assert 13 not in [int(k) for k in kinds if k is not None], "no pictures"
    text = " ".join(s.text_frame.text for s in _shapes(prs) if s.has_text_frame)
    for needle in ("Quarterly review", "Lead time", "4.2", "312", "EXAMPLE"):
        assert needle in text
    tables = [s for s in _shapes(prs) if s.has_table]
    assert len(tables) == 1
    cells = [[c.text for c in r.cells] for r in tables[0].table.rows]
    assert cells == [["Region", "Days"], ["North", "3.8"], ["South", "4.9"]]


def test_positions_match_the_ir_within_one_pixel(ir, tmp_path):
    prs = Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    by_name = {s.name: s for s in _shapes(prs)}
    s = ir["slides"][0]
    title = next(n for n in s["nodes"] if n["text"] and n["text"][0]["text"] == "Quarterly review")
    box = by_name[f"{title['id']}#text"]
    run = title["text"][0]["rect"]
    assert abs(box.left - run["x"] * PX) <= PX and abs(box.top - run["y"] * PX) <= PX
    card = next(n for n in s["nodes"] if n["border"].get("top") and n["radii"]["tl"] > 0)
    shape = by_name[card["id"]]
    w = card["border"]["top"]["width"]
    assert abs(shape.left - (card["rect"]["x"] + w / 2) * PX) <= PX


def test_wrapped_text_keeps_the_engine_line_breaks_and_wrap_is_off(ir, tmp_path):
    prs = Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    s = ir["slides"][0]
    para = next(n for n in s["nodes"] if n["text"] and n["text"][0]["text"].startswith("A paragraph"))
    assert len(para["text"]) >= 2
    shape = next(x for x in _shapes(prs) if x.name == f"{para['id']}#text")
    assert shape.text_frame.word_wrap is False
    breaks = shape.text_frame._txBody.xpath(".//a:br")  # noqa: SLF001
    assert len(breaks) == len(para["text"]) - 1


def test_notes_carry_speaker_notes_and_provenance(ir, tmp_path):
    prs = Presentation(export_pptx(ir, tmp_path / "d.pptx"))
    notes = prs.slides[0].notes_slide.notes_text_frame.text
    assert "Say hello" in notes and "facts `lead_time` from `facts`: 4.2 [EXAMPLE]" in notes


def test_unsupported_css_fails_unless_the_element_is_an_image(ir, tmp_path):
    bad = json.loads(json.dumps(ir))
    node = bad["slides"][0]["nodes"][1]
    bad["slides"][0]["css"]["unsupported"].append({"element": node["id"], "property": "background-image"})
    with pytest.raises(SlideExportError, match=r"a`.*background-image"):
        export_pptx(bad, tmp_path / "x.pptx")
    node["export"] = "image"
    export_pptx(bad, tmp_path / "x.pptx")


def test_slide_xml_has_the_timing_hook_and_leaves_output_unchanged(ir, tmp_path):
    from pptx import Presentation as P
    slide = P().slides.add_slide(P().slide_layouts[6])
    before = slide._element.xml  # noqa: SLF001
    SlideXml(slide).append_timing([{"anything": 1}])
    assert slide._element.xml == before  # noqa: SLF001


CHART_SLIDE = """import { Frame, Title, Chart } from "@spinagram/slides";
export default () => <Frame><Title>Deploys per week</Title>
  <Chart width={1500} height={560} spec={{ type: "column", categories: ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"],
    series: [{ name: "Deploys", values: [200, 240, 280, 260, 330, 420] }], reference: { value: 288, label: "avg 288" }, highlight: 5 }} /></Frame>;
"""


@pytest.fixture
def chart_ir(tmp_path):
    (tmp_path / "deck.tsx").write_text(
        'import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "c", component: A }] });\n')
    (tmp_path / "a.tsx").write_text(CHART_SLIDE)
    out = slides.build_ir(tmp_path)
    assert out["findings"] == []
    return out


def test_chart_is_native_with_embedded_data_and_a_pinned_plot_area(chart_ir, tmp_path):
    prs = Presentation(export_pptx(chart_ir, tmp_path / "c.pptx"))
    gfs = [s for s in _shapes(prs) if s.has_chart]
    assert len(gfs) == 1
    chart = gfs[0].chart
    assert list(chart.plots[0].categories) == ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"]
    assert list(chart.plots[0].series[0].values) == [200, 240, 280, 260, 330, 420]
    assert chart.part.chart_workbook.xlsx_part is not None, "Edit data needs the embedded workbook"
    node = next(n for n in chart_ir["slides"][0]["nodes"] if n["kind"]["type"] == "chart")
    lay, f = node["data"]["layout"], node["data"]["layout"]["frame"]
    manual = chart._chartSpace.xpath(".//c:plotArea/c:layout/c:manualLayout")[0]  # noqa: SLF001
    vals = {el.tag.split("}")[1]: el.get("val") for el in manual}
    assert vals["layoutTarget"] == "inner"
    assert float(vals["x"]) * f["w"] + f["x"] == pytest.approx(lay["plot"]["x"], abs=0.01)
    assert float(vals["h"]) * f["h"] == pytest.approx(lay["plot"]["h"], abs=0.01)
    va = chart.value_axis
    assert (va.minimum_scale, va.maximum_scale, va.major_unit) == (0, lay["y_max"], lay["y_step"])


def test_reference_line_and_label_are_shapes_aligned_within_two_pixels(chart_ir, tmp_path):
    prs = Presentation(export_pptx(chart_ir, tmp_path / "c.pptx"))
    node = next(n for n in chart_ir["slides"][0]["nodes"] if n["kind"]["type"] == "chart")
    ref = node["data"]["layout"]["reference"]
    shapes = {s.name: s for s in _shapes(prs)}
    line = shapes[f"{node['id']}#reference"]
    assert abs(line.top - ref["pos"] * PX) <= 2 * PX and abs(line.left - ref["from"] * PX) <= 2 * PX
    assert abs(line.width - (ref["to"] - ref["from"]) * PX) <= 2 * PX
    assert shapes[f"{node['id']}#reference-label"].text_frame.text == "avg 288"
    # the highlighted bar differs from the others in the chart XML
    chart = next(s for s in _shapes(prs) if s.has_chart).chart
    assert chart.plots[0].series[0].points[5].format.fill.fore_color.rgb != chart.plots[0].series[0].format.fill.fore_color.rgb


def test_list_items_become_paragraphs_with_native_bullets_and_keep_case_and_spacing(tmp_path):
    (tmp_path / "deck.tsx").write_text('import { defineDeck } from "@spinagram/slides";\nimport A from "./a";\nexport default defineDeck({ slides: [{ id: "l", component: A }] });\n')
    (tmp_path / "a.tsx").write_text('''import { Frame, List } from "@spinagram/slides";
export default () => <Frame><List items={["First item", "Second item"]} />
  <p style={{ textTransform: "uppercase", letterSpacing: 4, fontSize: 28 }}>shout</p></Frame>;
''')
    ir = slides.build_ir(tmp_path)
    assert ir["findings"] == []
    prs = Presentation(export_pptx(ir, tmp_path / "l.pptx"))
    boxes = [s for s in _shapes(prs) if s.has_text_frame and s.name.endswith("#text")]
    items = [b for b in boxes if b.text_frame.text in ("First item", "Second item")]
    assert len(items) == 2, [b.text_frame.text for b in boxes]
    for b in items:
        ppr = b.text_frame.paragraphs[0]._p.pPr  # noqa: SLF001
        assert ppr.find(qn("a:buChar")) is not None and int(ppr.get("marL")) > 0 and int(ppr.get("indent")) == -int(ppr.get("marL"))
    shout = next(b for b in boxes if b.text_frame.text == "SHOUT")
    assert shout.text_frame.paragraphs[0].runs[0]._r.rPr.get("spc") == "200"  # noqa: SLF001 (4 px = 2 pt = 200)
