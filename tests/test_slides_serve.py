"""`deck serve` (design T17): per-slide SVG endpoints, `slide` events on change, per-slide error payloads."""
from __future__ import annotations

import pytest

from spinagram import rust
from spinagram.cli import main

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pytest.importorskip("starlette")
from starlette.testclient import TestClient  # noqa: E402

from spinagram.ui.slides_server import DeckState, create_slides_app  # noqa: E402


@pytest.fixture
def deck(tmp_path):
    d = tmp_path / "demo"
    main(["deck", "new", str(d)])
    return d


def test_first_refresh_emits_one_event_per_slide_and_unchanged_refresh_none(deck):
    st = DeckState(deck)
    ev = st.refresh()
    assert [(e["id"], e["version"], e["error"]) for e in ev] == [("title", 1, None), ("kpis", 1, None)]
    assert st.refresh() == []


def test_editing_a_slide_bumps_only_that_slide(deck):
    st = DeckState(deck)
    st.refresh()
    p = deck / "slides" / "01-title.tsx"
    p.write_text(p.read_text().replace("Quarterly review", "Annual review"))
    ev = st.refresh()
    assert [(e["id"], e["version"]) for e in ev] == [("title", 2)]


def test_compile_error_lands_on_that_slide_and_keeps_the_last_good_svg(deck):
    st = DeckState(deck)
    st.refresh()
    good = st.slides["title"]["svg"]
    (deck / "slides" / "01-title.tsx").write_text("export default () => <div>;")
    ev = st.refresh()
    assert [e["id"] for e in ev] == ["title"] and "slides/01-title.tsx:1:" in ev[0]["error"]
    assert st.slides["title"]["svg"] == good and st.slides["kpis"]["error"] is None


def test_missing_data_is_a_per_slide_error_and_recovers(deck):
    st = DeckState(deck)
    st.refresh()
    p = deck / "slides" / "02-kpis.tsx"
    src = p.read_text()
    p.write_text(src.replace('fact("deploys")', 'fact("deploy")'))
    ev = st.refresh()
    assert ev[0]["id"] == "kpis" and "data-missing" in ev[0]["error"]
    p.write_text(src)
    assert st.refresh()[0]["error"] is None


def test_http_endpoints(deck):
    with TestClient(create_slides_app(deck, watch=False), base_url="http://127.0.0.1") as c:
        d = c.get("/api/deck").json()
        assert [s["id"] for s in d["slides"]] == ["title", "kpis"] and d["findings"] == []
        r = c.get("/api/slides/title.svg")
        assert r.status_code == 200 and r.headers["content-type"].startswith("image/svg+xml") and "<svg" in r.text
        assert c.get("/api/slides/nope.svg").status_code == 404
