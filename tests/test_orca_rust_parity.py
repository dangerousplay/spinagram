"""The Orca chat writer in Rust (``spinagram-core::orca``) gives the same names, pages and reply lines as Python."""
from __future__ import annotations

import random

import pytest

from spinagram import rust
from spinagram.backends import orca
from spinagram.backends.svg import to_svg

core = rust.core()
pytestmark = pytest.mark.skipif(core is None or not hasattr(core, "orca_page"), reason="needs the Rust core")

TEXTS = ["Q01", "EX2 — when/why?", "///", "", ".a..b-", "日本 diagram", "a\tb\nc", "Say \"hi\" 'x' <y> & z",
         " x\x1fy\u3000z\u2028w\u00a0v\x85u ", "--..--", "ok_name-1.2", "ünïcødé ✓"]


def _random_texts(n: int = 2000) -> list[str]:
    rnd = random.Random(7)
    alphabet = "aZ09._- /\\\"'<>&\t\n\x0b\x0c\r\x1c\x1d\x1e\x1f\x85\xa0\u1680\u2000\u200a\u2028\u2029\u202f\u205f" \
               "\u3000\u180e\u200b\ufeffé日✓"
    return ["".join(rnd.choice(alphabet) for _ in range(rnd.randint(0, 24))) for _ in range(n)]


@pytest.mark.parametrize("text", TEXTS + _random_texts())
def test_names_and_lines(text):
    assert core.orca_safe_name(text) == orca._safe_name(text)
    assert core.orca_directive("p-1.html", text) == orca._directive("p-1.html", text)
    svg = text.encode("utf-8")
    assert core.orca_stem(text, svg) == orca._stem(text, svg)


@pytest.mark.parametrize("size", [(1920, 1080), (2.5, 3.5), (0.5, 1.5), (-0.4, 1e6 + 0.5), (1234.5678, 99.4999)])
@pytest.mark.parametrize("title,id_,background", [("Web app", "Q01", "#ffffff"), ("", "A&B", ""),
                                                  ("x \"y\" <z>", "id'1", "#0b0f15"), ("ü", "日本", "white")])
def test_page(size, title, id_, background):
    args = (title, id_, "spinagram/a-1.svg", background, float(size[0]), float(size[1]))
    assert core.orca_page(*args) == orca._page(*args)


def test_example_scenes():
    from example_scenes import example_scenes

    for sc in example_scenes()[:12]:
        svg = to_svg(sc).encode("utf-8")
        args = (sc.title or "", sc.id, "spinagram/x.svg", str(sc.background or ""), float(sc.width), float(sc.height))
        assert core.orca_page(*args) == orca._page(*args), sc.id
        assert core.orca_stem(sc.slug, svg) == orca._stem(sc.slug, svg), sc.id
