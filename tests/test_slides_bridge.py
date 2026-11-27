"""Slides bridge (design T10): a deck folder goes through the Rust core and comes back as IR and SVG."""
from __future__ import annotations

import json

import pytest

from spinagram import rust, slides

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core (SPINAGRAM_RUST=0 uses the Python reference)")

DECK = """import { defineDeck } from "@spinagram/slides";
import Title from "./slides/title";
import Kpis from "./slides/kpis";
export default defineDeck({
  title: "Example Co review",
  data: { facts: { kind: "facts", path: "data/facts.json", example: true }, lead: { kind: "csv", path: "data/lead.csv" } },
  slides: [{ id: "title", component: Title, notes: "Welcome" }, { id: "kpis", component: Kpis }],
});
"""
TITLE = """import { Frame, Title, Text } from "@spinagram/slides";
export default () => <Frame><Title>Quarterly review</Title><Text>Synthetic numbers for illustration.</Text></Frame>;
"""
KPIS = """import { Frame, Row, Stat, Table, fact, csv } from "@spinagram/slides";
export default () => {
  const rows = csv("lead");
  return <Frame><Row><Stat label="Lead time" value={fact("lead_time")} /></Row>
    <Table columns={["Quarter", "Days"]} rows={rows.map((r) => [String(r.quarter), String(r.days)])} numeric={[1]} /></Frame>;
};
"""
FACTS = {"facts": [{"id": "lead_time", "label": "Lead time", "format": "float", "decimals": 1, "value": 4.2}]}


@pytest.fixture
def deck(tmp_path):
    (tmp_path / "slides").mkdir()
    (tmp_path / "data").mkdir()
    (tmp_path / "deck.tsx").write_text(DECK)
    (tmp_path / "slides" / "title.tsx").write_text(TITLE)
    (tmp_path / "slides" / "kpis.tsx").write_text(KPIS)
    (tmp_path / "data" / "facts.json").write_text(json.dumps(FACTS))
    (tmp_path / "data" / "lead.csv").write_text("quarter,days\nQ1,4.9\nQ2,4.2\n")
    return tmp_path


def test_config_lists_slides_and_sources(deck):
    cfg = slides.deck_config(deck)
    assert [s["id"] for s in cfg["slides"]] == ["title", "kpis"]
    assert cfg["data"]["facts"]["example"] is True


def test_build_returns_ir_with_notes_provenance_and_no_findings(deck):
    ir = slides.build_ir(deck)
    assert ir["findings"] == [] and ir["title"] == "Example Co review"
    title, kpis = ir["slides"]
    assert title["notes"] == "Welcome"
    assert sorted(p["id"] for p in kpis["provenance"]) == ["lead", "lead_time"]
    assert {p["id"]: p["example"] for p in kpis["provenance"]} == {"lead": False, "lead_time": True}
    node = next(n for n in title["nodes"] if n["text"])
    assert node["text"][0]["text"] == "Quarterly review" and node["opacity"] == 1.0 and node["id"].startswith("title/")


def test_svg_of_a_slide_is_text_and_shapes(deck):
    ir = slides.build_ir(deck)
    svg = slides.render_svg(ir, "kpis")
    assert svg.startswith("<svg ") and ">EXAMPLE<" in svg and ">4.2<" in svg


def test_missing_fact_names_slide_and_id(deck):
    (deck / "slides" / "kpis.tsx").write_text(KPIS.replace('fact("lead_time")', 'fact("lead_tme")'))
    ir = slides.build_ir(deck)
    errs = slides.errors(ir)
    assert [(f["rule"], f["slide"]) for f in errs] == [("data-missing", "kpis")] and "lead_tme" in errs[0]["message"]
    assert [s["id"] for s in ir["slides"]] == ["title"]


def test_non_numeric_csv_cell_names_file_row_and_column(deck):
    (deck / "data" / "lead.csv").write_text("quarter,days\nQ1,4.9\nQ2,n/a\n")
    with pytest.raises(slides.SlidesError, match=r"data/lead.csv: row 3, column 'days': 'n/a' is not a number"):
        slides.build_ir(deck)


def test_compile_error_names_file_and_line(deck):
    (deck / "slides" / "title.tsx").write_text("export default () => <div>;")
    with pytest.raises(slides.SlidesError, match=r"slides/title.tsx:1:"):
        slides.build_ir(deck)


def test_data_paths_cannot_leave_the_deck(deck):
    (deck / "deck.tsx").write_text(DECK.replace("data/lead.csv", "../secret.csv"))
    with pytest.raises(slides.SlidesError, match="leaves the deck folder"):
        slides.build_ir(deck)


def test_folder_without_deck_tsx_is_an_error(tmp_path):
    with pytest.raises(slides.SlidesError, match="no deck.tsx"):
        slides.build_ir(tmp_path)
