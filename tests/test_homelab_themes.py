"""Built-in themes `homelab` and `homelab-light` (HLB-20, HLB-21, HLB-23)."""
from __future__ import annotations

from pathlib import Path

import pytest
from fontTools.ttLib import TTFont

from spinagram import Theme
from spinagram.text import measure

ICONS = ["cpu", "ram", "ssd", "hdd", "nic", "gpu", "shield", "block", "dhcp", "antenna"]


@pytest.fixture(scope="module")
def dark():
    return Theme.load("homelab")


@pytest.fixture(scope="module")
def light():
    return Theme.load("homelab-light")


def test_both_themes_load(dark, light):
    assert dark.get("name") == "homelab" and light.get("name") == "homelab-light"
    assert dark.get("canvas", "width") == 2400 == light.get("canvas", "width")
    assert dark.get("homelab", "speeds") == {"10G": 9.5, "2.5G": 3.8, "1G": 2.4, "100M": 1.4}


def test_light_differs_only_in_colours_and_accent(dark, light):
    def strip(t):
        d = {k: v for k, v in t.data.items() if k not in ("name", "extends", "_root", "_css", "colors")}
        d["canvas"] = {k: v for k, v in d["canvas"].items() if k not in ("background", "grid")}
        d["homelab"] = {k: v for k, v in d["homelab"].items() if k not in ("accent", "trunk")}
        d["styles"] = {**d["styles"], "node": {k: {**v, "tone": None} for k, v in d["styles"]["node"].items()}}
        return d

    assert strip(dark) == strip(light)
    assert set(dark.data["colors"]) == set(light.data["colors"])
    assert dark.color("panel") != light.color("panel")
    assert dark.get("homelab", "accent", "max_luminance") is None
    assert light.get("homelab", "accent", "max_luminance") == 0.14
    assert dark.get("homelab", "trunk", "core") != light.get("homelab", "trunk", "core")
    # cards are dark in dark mode and light in light mode: icons pick the matching ink
    hl = ("default", "panel", "chip", "trunk")
    assert {dark.get("styles", "node", k, "tone") for k in hl} == {"dark"}
    assert {light.get("styles", "node", k, "tone") for k in hl} == {"light"}


def test_palette_values(dark, light):
    assert dark.get("canvas", "background") == "#0b0f15" and dark.color("trunk") == "#D5DDE6"
    assert light.get("canvas", "background") == "#f5f7fa" and light.color("trunk") == "#475569"


def test_fonts_are_measured_from_the_bundled_files(dark, light):
    for t in (dark, light):
        for role, weights in (("body", (400, 500, 700)), ("mono", (400, 500))):
            for w in weights:
                f = t.font(role, w, 20)
                assert f.file is not None and f.file.is_file() and f.file.stat().st_size > 10_000
                assert f.file.is_relative_to(Path(dark.root))  # the light theme inherits the dark theme's files
    sans, mono = dark.font("body", 400, 20), dark.font("mono", 400, 20)
    assert sans.family == "Fira Sans" and mono.family == "Fira Code"
    assert measure("iiiiiiiiii", mono) == pytest.approx(10 * measure("W", mono))  # monospaced
    assert measure("iiiiiiiiii", sans) < measure("WWWWWWWWWW", sans)
    upm = TTFont(mono.file)["head"].unitsPerEm
    assert measure("a", mono) == pytest.approx(TTFont(mono.file)["hmtx"]["a"][0] / upm * 20, abs=0.1)
    assert dark.font("body", 700, 20).file.name == "FiraSans-Bold.ttf"
    assert dark.font("mono", 500, 20).file.name == "FiraCode-Medium.ttf"


def test_font_licences_are_kept():
    fonts = Path(Theme.load("homelab").root) / "fonts"
    for name in ("OFL-FiraSans.txt", "OFL-FiraCode.txt"):
        assert "SIL Open Font License" in (fonts / name).read_text()


@pytest.mark.parametrize("theme", ["homelab", "homelab-light"])
def test_glyph_icons_resolve_by_bare_name_per_tone(theme):
    t = Theme.load(theme)
    for name in ICONS:
        on_dark, on_light = t.icon(f"glyph-{name}", "dark"), t.icon(f"glyph-{name}", "light")
        assert on_dark is not None and on_dark.name == f"glyph-{name}-light.svg", name  # light ink on dark cards
        assert on_light is not None and on_light.name == f"glyph-{name}-dark.svg", name


def test_glyph_inks_and_the_notice():
    icons = Path(Theme.load("homelab").root) / "icons"
    assert "MIT License" in (icons / "LICENSE").read_text() and "Goblinmine" in (icons / "LICENSE").read_text()
    for name in ICONS:
        light_ink, dark_ink = (icons / f"glyph-{name}-light.svg").read_text(), (icons / f"glyph-{name}-dark.svg").read_text()
        assert "currentColor" not in light_ink + dark_ink  # an <image> would draw currentColor black
        if light_ink != dark_ink:  # glyphs drawn in the ink colour (the shield brings its own colours)
            assert "#c9d1d9" in light_ink and "#445569" in dark_ink and "#c9d1d9" not in dark_ink
