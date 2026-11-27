"""Q3: wrapped `lines:` entries reserve their height and `check` finds text that would overlap inside a node."""
from __future__ import annotations

import dataclasses

from spinagram import api, qa, yaml_io
from spinagram.text import measure
from spinagram.theme import Theme

SPEC = """id: lines
title: Lines
nodes:
  - id: n
    at: [100, 150, {w}, 430]
    title: Plataforma
    lines: [Repositório e pipeline criados, Segredos e observabilidade embutidos, Políticas checadas no MR]
    body_size: 18
"""


def _scene(tmp_path, w):
    p = tmp_path / "d.yaml"
    p.write_text(SPEC.format(w=w))
    return api.scenes([yaml_io.load(p)[0]], Theme.load(None))[0]


def _node(scene):
    return next(i for i in scene.items if getattr(i, "id", None) == "n")


def test_wrapped_entries_reserve_their_lines_and_do_not_overlap(tmp_path):
    for w in (300, 360, 400):
        sc = _scene(tmp_path, w)
        n = _node(sc)
        bx, by, bw, bh = n.label.box
        placed = n.label.place()
        body = placed[-1][0]
        assert len(body.lines) >= 3 and all(measure(ln, body.font) <= bw + 0.5 for ln in body.lines)
        for (a, _x, atop), (_b, _y, btop) in zip(placed, placed[1:]):
            assert btop >= atop + a.height - 0.01, "the next block starts below the wrapped lines above it"
        assert placed[-1][2] + body.height <= by + bh + 0.5
        assert [i for i in qa.check(sc) if i.kind == "node-text-overlap"] == []


def test_check_flags_a_line_that_would_wrap_over_the_next_one(tmp_path):
    sc = _scene(tmp_path, 300)
    n = _node(sc)
    body = n.label.blocks[-1]
    # what the old layout produced: the wrapped entry kept as one over-wide line, so the extra line lands on the next one
    n.label.blocks[-1] = dataclasses.replace(body, lines=list(body.paragraphs))
    found = [i for i in qa.check(sc) if i.kind == "node-text-overlap"]
    assert found and found[0].severity == "P0" and "overlaps the next line" in found[0].detail
