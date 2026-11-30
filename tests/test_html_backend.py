"""HTML backend (HLB-30..34): one self-contained page, pan/zoom, clickable links, service search for homelab."""
from __future__ import annotations

import re
from pathlib import Path

import pytest

from spinagram import Diagram, Homelab
from spinagram.api import render, scenes
from spinagram.backends.html import to_html
from spinagram.yaml_io import load

EX = Path(__file__).parent.parent / "examples" / "homelab"


@pytest.fixture(scope="module")
def page(tmp_path_factory):
    out = tmp_path_factory.mktemp("html")
    [d] = load(EX / "reference.yaml")
    [p] = [x for x in render([d], out, formats=["html"]) if x.name.startswith("HOMELAB01")]
    return p


def test_one_self_contained_file(page):
    text = page.read_text()
    assert text.startswith("<!doctype html>") and "<svg" in text and "<script>" in text
    resources = re.findall(r'(?:src|@import|url\()\s*=?\s*["\']?(https?://[^"\')\s]+)', text)
    assert resources == []  # no external resources; only link hrefs point outside
    assert "https://sonarr.redacted.com" in text  # hostnames are links (HLB-31)
    assert "secret" not in text and "example.com" not in text  # redacted like the PNG (HLB-34)


def test_search_data_only_for_homelab():
    [d] = load(EX / "small.yaml")
    html = to_html(scenes([d])[0])
    assert 'id="q"' in html and '"target": "hl-chip-pve-201"' in html
    plain = Diagram("P", "Plain")
    plain.add("box", "A", id="a", x=100, y=200, w=200, h=80)
    html = to_html(scenes([plain])[0])
    assert 'id="q"' not in html and "const SERVICES=[]" in html and "<svg" in html


def test_script_cannot_be_closed_by_data():
    h = Homelab.from_inventory({"id": "X", "vlans": [{"key": "1", "name": "L"}], "servers": [
        {"id": "s", "name": "s", "zones": [{"vlan": "1", "groups": [{"name": "g", "guests": [
            {"id": "1", "name": "</script><b>x"}]}]}]}]})
    html = to_html(scenes([h])[0])
    assert "</script><b>x" not in html and "<\\/script><b>x" in html


def test_pan_zoom_and_search_in_a_browser(page):
    sync = pytest.importorskip("playwright.sync_api")
    with sync.sync_playwright() as pw:
        try:
            browser = pw.chromium.launch()
        except Exception as e:  # noqa: BLE001 - no browser installed
            pytest.skip(f"no chromium: {e}")
        pg = browser.new_page(viewport={"width": 1400, "height": 900})
        pg.goto(page.as_uri())
        t0 = pg.eval_on_selector("#stage", "e => e.style.transform")
        assert "scale(" in t0  # fitted on load
        pg.click('[data-z="in"]')
        t1 = pg.eval_on_selector("#stage", "e => e.style.transform")
        assert t1 != t0
        pg.mouse.move(700, 500)
        pg.mouse.down()
        pg.mouse.move(600, 420, steps=4)
        pg.mouse.up()
        assert pg.eval_on_selector("#stage", "e => e.style.transform") != t1  # dragged
        pg.keyboard.press("/")
        assert pg.evaluate("document.activeElement.id") == "q"
        pg.keyboard.type("sonarr-ani")
        assert pg.eval_on_selector("#results", "e => !e.hidden") and "Sonarr-Ani" in pg.inner_text("#results")
        pg.keyboard.press("Enter")
        assert pg.eval_on_selector('[data-id="hl-chip-homelab01-154"], [data-id="hl-chip-terra-154"]',
                                   "e => e.classList.contains('hit')")
        browser.close()
