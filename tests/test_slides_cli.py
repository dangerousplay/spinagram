"""`spinagram deck new|check|build` (design T16) and the compatible `deck <deck.yaml>` mode."""
from __future__ import annotations

import pytest

from spinagram import rust
from spinagram.cli import main

pytestmark = pytest.mark.skipif(rust.core() is None, reason="slides need the Rust core")
pptx = pytest.importorskip("pptx")


def test_new_check_build_end_to_end(tmp_path, capsys):
    demo = tmp_path / "demo"
    assert main(["deck", "new", str(demo)]) == 0
    assert (demo / "deck.tsx").is_file() and (demo / "slides" / "02-kpis.tsx").is_file()
    assert main(["deck", "check", str(demo)]) == 0
    out = capsys.readouterr().out
    assert "2 slide(s) rendered, 0 error(s)" in out
    assert main(["deck", "build", str(demo), "-f", "pptx"]) == 0
    built = demo / "build" / "demo.pptx"
    prs = pptx.Presentation(built)
    assert len(prs.slides) == 2
    text = " ".join(s.text_frame.text for sl in prs.slides for s in sl.shapes if s.has_text_frame)
    assert "Quarterly review" in text and "4.2" in text and "EXAMPLE" in text
    assert any(s.has_table for s in prs.slides[1].shapes)
    assert main(["deck", "build", str(demo), "-f", "svg"]) == 0
    assert (demo / "build" / "svg" / "kpis.svg").read_text().startswith("<svg ")


def test_new_refuses_an_existing_deck(tmp_path):
    main(["deck", "new", str(tmp_path / "d")])
    with pytest.raises(SystemExit) as e:
        # main() turns ValueError into exit code 2 through the wrapper; call it the way the console script does
        raise SystemExit(main(["deck", "new", str(tmp_path / "d")]))
    assert e.value.code == 2


def test_check_exits_non_zero_with_findings_and_build_stops(tmp_path, capsys):
    demo = tmp_path / "demo"
    main(["deck", "new", str(demo)])
    (demo / "slides" / "01-title.tsx").write_text(
        'import { Frame } from "@spinagram/slides";\nexport default () => <Frame><div style={{ width: 80, height: 80, clipPath: "circle(50%)", backgroundColor: "#333" }} /></Frame>;\n')
    assert main(["deck", "check", str(demo)]) == 1
    err = capsys.readouterr().err
    assert "unsupported-css" in err and "clip-path" in err and "title" in err
    assert main(["deck", "build", str(demo)]) == 1


def test_missing_fact_fails_check_naming_the_slide(tmp_path, capsys):
    demo = tmp_path / "demo"
    main(["deck", "new", str(demo)])
    (demo / "slides" / "02-kpis.tsx").write_text((demo / "slides" / "02-kpis.tsx").read_text().replace('fact("deploys")', 'fact("deploy")'))
    assert main(["deck", "check", str(demo)]) == 1
    assert "data-missing" in capsys.readouterr().err


def test_deck_yaml_mode_still_dispatches_to_the_html_deck(tmp_path, monkeypatch, capsys):
    seen = {}

    def fake(deck, theme, out):
        seen["args"] = (deck, theme, out)
        return "built.html"

    monkeypatch.setattr("spinagram.deck.build_deck", fake)
    assert main(["deck", str(tmp_path / "deck.yaml"), "-o", "x.html"]) == 0
    assert seen["args"] == (str(tmp_path / "deck.yaml"), None, "x.html") and "built.html" in capsys.readouterr().out


def test_build_out_may_be_a_directory_or_a_file_and_formats_may_be_a_list(tmp_path, capsys):
    demo = tmp_path / "demo"
    main(["deck", "new", str(demo)])
    out = tmp_path / "out"
    out.mkdir()
    assert main(["deck", "build", str(demo), "-f", "pptx", "-o", str(out)]) == 0
    assert (out / "demo.pptx").is_file()
    assert main(["deck", "build", str(demo), "-f", "pptx", "-o", str(tmp_path / "x" / "f.pptx")]) == 0
    assert (tmp_path / "x" / "f.pptx").is_file()
    both = tmp_path / "both"
    assert main(["deck", "build", str(demo), "-f", "svg,pptx", "-o", str(both) + "/"]) == 0
    assert (both / "demo.pptx").is_file() and (both / "svg" / "title.svg").is_file()
    assert main(["deck", "build", str(demo), "-f", "svg,pptx", "-o", str(tmp_path / "one.pptx")]) == 2
    assert main(["deck", "build", str(demo), "-f", "pdf"]) == 2
    assert "unknown format" in capsys.readouterr().err


def test_new_archetype_adds_neutral_slides_that_check_and_build(tmp_path, capsys):
    deck = tmp_path / "arch"
    for name in ("title", "kpis", "chart", "table", "timeline", "diagram"):
        assert main(["deck", "new", str(deck), "--archetype", name]) == 0
    text = (deck / "deck.tsx").read_text()
    assert text.count("component:") == 6 and 'id: "chart"' in text
    assert (deck / "slides" / "03-chart.tsx").is_file() and (deck / "specs" / "diagram.yaml").is_file()
    capsys.readouterr()
    assert main(["deck", "check", str(deck)]) == 0
    assert "6 slide(s) rendered, 0 error(s)" in capsys.readouterr().out
    assert main(["deck", "build", str(deck), "-f", "pptx"]) == 0
    assert len(pptx.Presentation(deck / "build" / "arch.pptx").slides) == 6
    assert main(["deck", "new", str(deck), "--archetype", "chart"]) == 0  # the same archetype again gets a unique id
    assert 'id: "chart-7"' in (deck / "deck.tsx").read_text()
    assert main(["deck", "new", str(deck), "--archetype", "nope"]) == 2
    assert "unknown archetype" in capsys.readouterr().err
