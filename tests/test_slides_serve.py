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


FIXTURE = __import__("pathlib").Path(__file__).resolve().parent.parent / "rust" / "spinagram-wasm" / "tests" / "golden" / "slides-basic.json"


def test_browser_bundle_matches_the_committed_wasm_fixture():
    """`rust/spinagram-wasm/tests/slides.test.ts` renders this bundle in a JS engine + wasm and compares it with the native SVGs.
    Regenerate with UPDATE_GOLDEN=1."""
    import json
    import os
    from pathlib import Path

    from spinagram import slides
    deck = Path(__file__).resolve().parent.parent / "slide-decks" / "basic"
    ir = slides.build_ir(deck)
    fresh = {"bundle": slides.browser_bundle(deck), "svgs": {s["id"]: slides.render_svg(ir, s["id"]) for s in ir["slides"]
                 if not any(n["kind"]["type"] == "diagram" for n in s["nodes"])}}  # the browser path does not draw <Diagram> yet
    text = json.dumps(fresh, indent=1, sort_keys=True) + "\n"
    if os.environ.get("UPDATE_GOLDEN") == "1":
        FIXTURE.write_text(text)
    assert FIXTURE.read_text() == text, "fixture is stale: UPDATE_GOLDEN=1 uv run pytest tests/test_slides_serve.py"


def test_browser_endpoints_serve_bundle_runtime_and_fonts(deck):
    with TestClient(create_slides_app(deck, watch=False), base_url="http://127.0.0.1") as c:
        b = c.get("/api/deck/bundle").json()
        assert b["entry"] == "deck.tsx" and "__sp_define" in b["script"] and len(b["css"]) >= 2
        assert [s["id"] for s in b["config"]["slides"]] == ["title", "kpis"] and "facts" in b["data"]
        assert "__sp_mount_slide" in c.get("/api/deck/runtime.js").text
        assert c.get("/api/deck/fonts/0").content[:4] in (b"\x00\x01\x00\x00", b"true", b"OTTO")
        assert c.get("/api/deck/fonts/9").status_code == 404


def test_dark_mode_swaps_only_the_token_block_and_notifies(deck):
    with TestClient(create_slides_app(deck, watch=False), base_url="http://127.0.0.1") as c:
        light = c.get("/api/slides/title.svg").text
        assert c.put("/api/deck/mode", json={"mode": "dark"}).status_code == 403  # needs the guard header
        h = {"X-Spinagram": "1"}
        assert c.put("/api/deck/mode", json={"mode": "neon"}, headers=h).status_code == 400
        assert c.put("/api/deck/mode", json={"mode": "dark"}, headers=h).json() == {"mode": "dark"}
        dark = c.get("/api/slides/title.svg").text
        assert dark != light and "#10151b" in dark and "#10151b" not in light
        assert c.get("/api/deck").json()["slides"][0]["version"] == 2
        assert dark.replace("#10151b", "#ffffff").replace("#e8edf2", "#1f2933") != "" and light.count("<text") == dark.count("<text")


def test_a_saved_slide_reaches_the_event_stream_within_a_second(deck):
    import time
    with TestClient(create_slides_app(deck, watch=True), base_url="http://127.0.0.1") as c:
        v0 = c.get("/api/deck").json()["slides"][0]["version"]
        p = deck / "slides" / "01-title.tsx"
        p.write_text(p.read_text().replace("Quarterly review", "Changed title"))
        t0 = time.monotonic()
        while time.monotonic() - t0 < 5:
            if c.get("/api/deck").json()["slides"][0]["version"] > v0:
                break
            time.sleep(0.05)
        elapsed = time.monotonic() - t0
        assert c.get("/api/deck").json()["slides"][0]["version"] == v0 + 1
        assert elapsed < 1.0, f"hot reload took {elapsed:.2f}s"
