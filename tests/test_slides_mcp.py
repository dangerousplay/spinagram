"""M4 P6: MCP tools `slide_check` and `deck_build` return what the CLI prints and stay inside the root."""
from __future__ import annotations

import shutil
from pathlib import Path

import pytest

from spinagram import rust
from spinagram.cli import main
from spinagram.mcp_server.tools import Tools

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pptx = pytest.importorskip("pptx")


@pytest.fixture
def root(tmp_path):
    r = tmp_path / "root"
    r.mkdir()
    main(["deck", "new", str(r / "demo")])
    return r


def test_slide_check_returns_counts_and_findings_like_the_cli(root, capsys):
    t = Tools(root)
    assert t.slide_check("demo") == {"slides": 2, "errors": 0, "findings": []}
    (root / "demo" / "slides" / "02-kpis.tsx").write_text((root / "demo" / "slides" / "02-kpis.tsx").read_text().replace('fact("deploys")', 'fact("nope")'))
    bad = t.slide_check("demo")
    assert bad["errors"] == 1 and "data-missing" in bad["findings"][0] and "kpis" in bad["findings"][0]
    capsys.readouterr()
    assert main(["deck", "check", str(root / "demo")]) == 1
    assert bad["findings"][0].strip() in capsys.readouterr().err


def test_deck_build_writes_under_the_root_and_refuses_a_broken_deck(root):
    t = Tools(root)
    r = t.deck_build("demo", ["pptx", "svg"])
    assert r["built"] and "demo/build/demo.pptx" in r["written"] and "demo/build/svg/title.svg" in r["written"]
    assert len(pptx.Presentation(root / "demo" / "build" / "demo.pptx").slides) == 2
    (root / "demo" / "slides" / "01-title.tsx").write_text("export default () => <div>;")
    with pytest.raises(ValueError):
        t.deck_build("demo")


def test_paths_cannot_leave_the_root(root, tmp_path):
    outside = tmp_path / "outside"
    shutil.copytree(root / "demo", outside)
    t = Tools(root)
    with pytest.raises(ValueError, match="outside root"):
        t.slide_check("../outside")
    with pytest.raises(ValueError, match="outside root"):
        t.deck_build("demo", out="../escape")
    assert not (tmp_path / "escape").exists()
    with pytest.raises(ValueError, match="unknown format"):
        t.deck_build("demo", ["pdf"])


def test_the_server_registers_both_tools(root):
    from spinagram.mcp_server.server import build
    names = {t.name for t in __import__("asyncio").run(build(Tools(root)).list_tools())}
    assert {"slide_check", "deck_build"} <= names
