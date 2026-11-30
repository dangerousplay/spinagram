"""Redaction for public posts (HLB-26..28): the real domain and SSID names never reach a shared output."""
from __future__ import annotations

import zipfile
from pathlib import Path

import pytest

from spinagram import Homelab, rust
from spinagram.api import render

LAB = {
    "id": "R", "title": "Lab",
    "meta": {"domain": "secret-home.net"},
    "redact": {"domain": True, "domain_placeholder": "redacted.com", "ssid_names": True},
    "vlans": [{"key": "10", "name": "LAN", "color": "#58a6ff"}],
    "internet": {"cloud_services": [{"name": "DNS", "note": "*.{domain} at the registrar"}]},
    "switches": [{"id": "sw", "name": "SW", "ports": [{"name": "1", "to": "ap", "untagged": "10"},
                                                      {"name": "2", "to": "srv", "tagged": ["10"]}]}],
    "devices": [{"id": "ap", "name": "AP", "type": "access point", "vlan": "10"}],
    "ssids": [{"name": "MySecretWifi", "redacted": "Home", "vlan": "10"}],
    "servers": [{"id": "srv", "name": "srv", "zones": [{"vlan": "10", "groups": [{"name": "Apps", "guests": [
        {"id": "1", "name": "Wiki", "host": "wiki", "note": "docs at wiki.secret-home.net"}]}]}]}],
}
# PNG without the Rust core goes through Chromium, which the pure-Python CI job does not install
FORMATS = ["svg", "png", "pptx", "figma", "excalidraw"] if rust.core() is not None else ["svg", "pptx", "figma", "excalidraw"]


def _all_text(paths: list[Path]) -> str:
    out = []
    for p in paths:
        if p.suffix == ".pptx":
            with zipfile.ZipFile(p) as z:
                out += [z.read(n).decode("utf-8", "replace") for n in z.namelist()]
        else:
            out.append(p.read_bytes().decode("utf-8", "replace"))
    return "\n".join(out)


def test_redacted_by_default(tmp_path, monkeypatch):
    monkeypatch.delenv("SPINAGRAM_UNREDACTED", raising=False)
    paths = render([Homelab.from_inventory(LAB)], tmp_path, formats=FORMATS)
    text = _all_text(paths)
    assert "secret-home" not in text and "MySecretWifi" not in text
    assert "wiki.redacted.com" in _all_text([p for p in paths if p.suffix == ".svg"])
    assert "*.redacted.com" in text  # {domain} templates use the placeholder
    assert all("unredacted" not in p.name for p in paths)


@pytest.mark.parametrize("how", ["env", "arg"])
def test_unredacted_shows_real_values_under_another_name(tmp_path, monkeypatch, how):
    if how == "env":
        monkeypatch.setenv("SPINAGRAM_UNREDACTED", "1")
        h = Homelab.from_inventory(LAB)
    else:
        monkeypatch.delenv("SPINAGRAM_UNREDACTED", raising=False)
        h = Homelab.from_inventory(LAB, unredacted=True)
    paths = render([h], tmp_path, formats=["svg"])
    svg = _all_text(paths)
    assert "wiki.secret-home.net" in svg and "MySecretWifi" in svg
    assert [p.name for p in paths if p.suffix == ".svg"] == ["R-lab-unredacted.svg"]


def test_no_redact_section_renders_real_values_under_the_normal_name(tmp_path, monkeypatch):
    monkeypatch.delenv("SPINAGRAM_UNREDACTED", raising=False)
    data = {k: v for k, v in LAB.items() if k != "redact"}
    paths = render([Homelab.from_inventory(data)], tmp_path, formats=["svg"])
    assert "wiki.secret-home.net" in _all_text(paths) and paths[0].name == "R-lab.svg"


def test_html_services_follow_redaction(monkeypatch):
    from spinagram import Theme

    monkeypatch.delenv("SPINAGRAM_UNREDACTED", raising=False)
    h = Homelab.from_inventory(LAB)
    h.expand(Theme.load("homelab"))
    assert "secret-home" not in str(h.meta["homelab"])
