"""Orca chat backend: SVG + page in the chat's scratch folder, and `render --orca` prints the ::orca-visual lines."""
from __future__ import annotations

import re
from pathlib import Path

import pytest

from spinagram.api import render, scenes
from spinagram.backends import available
from spinagram.backends.svg import to_svg
from spinagram.backends.orca import ENV, OrcaBackend, directive, safe_name
from spinagram.cli import main
from spinagram.yaml_io import load

SPEC = Path(__file__).parent.parent / "examples" / "decision.yaml"
NAME = re.compile(r"^[A-Za-z0-9._-]+\.html$")


def test_registered():
    assert "orca" in available()


def test_writes_svg_and_page(tmp_path):
    written = render(load(SPEC), tmp_path, formats=["orca"])
    [svg] = [p for p in written if p.suffix == ".svg"]
    [page] = [p for p in written if p.suffix == ".html"]
    assert svg.parent == tmp_path / "spinagram" and page.parent == tmp_path  # page directly in the folder
    assert NAME.match(page.name)
    text = page.read_text()
    assert f'src="spinagram/{svg.name}"' in text
    assert "100vh" not in text and "max-width" not in text  # Orca fits the frame; no viewport sizing
    assert len(text.encode()) < 512 * 1024
    assert svg.read_text().lstrip().startswith(("<svg", "<?xml"))


def test_name_changes_with_content(tmp_path):
    [sc] = scenes(load(SPEC))
    first = OrcaBackend().render([sc], tmp_path)
    again = OrcaBackend().render([sc], tmp_path)
    assert first == again  # same drawing, same file: no duplicates
    sc.title = sc.title + " v2"
    sc.items = sc.items[:-1]
    changed = OrcaBackend().render([sc], tmp_path)
    assert changed[1].name != first[1].name  # a new drawing gets a new page name, as Orca asks


def test_directive_and_names():
    assert directive(Path("/x/y/a-1.html"), 'Say "hi"\nnow') == "::orca-visual{file=\"a-1.html\" title=\"Say 'hi' now\"}"
    assert safe_name("EX2 — when/why?") == "EX2-when-why"
    assert safe_name("///") == "diagram"


def test_cli_prints_directives(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv(ENV, str(tmp_path))
    assert main(["render", str(SPEC), "--orca"]) == 0
    out = capsys.readouterr().out.strip().splitlines()
    assert len(out) == 1 and out[0].startswith('::orca-visual{file="')
    file = re.search(r'file="([^"]+)"', out[0]).group(1)
    assert (tmp_path / file).is_file()
    assert not (Path.cwd() / "out" / file).exists()


def test_cli_without_scratch_dir(monkeypatch, capsys):
    monkeypatch.delenv(ENV, raising=False)
    assert main(["render", str(SPEC), "--orca"]) == 2
    assert ENV in capsys.readouterr().err


def test_cli_out_overrides_env(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv(ENV, str(tmp_path / "env"))
    assert main(["render", str(SPEC), "--orca", "-o", str(tmp_path / "mine")]) == 0
    assert list((tmp_path / "mine").glob("*.html")) and not (tmp_path / "env").exists()


@pytest.mark.parametrize("fonts", ["subset", "embed", "link"])
def test_fonts_option(tmp_path, fonts):
    [sc] = scenes(load(SPEC))
    svg = OrcaBackend(fonts=fonts).render([sc], tmp_path)[0].read_text()
    assert svg == to_svg(sc, fonts)  # the SVG is exactly what the svg backend draws with these fonts


def test_bad_fonts():
    with pytest.raises(ValueError):
        OrcaBackend(fonts="nope")
