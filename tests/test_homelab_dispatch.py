"""YAML ``type:`` dispatch and the Diagram._expand hook (HLB-01)."""
from __future__ import annotations

import sys
import types

import pytest

from spinagram import Diagram, Theme
from spinagram.api import scenes
from spinagram.layout import build_scene
from spinagram.yaml_io import from_dict


def test_unknown_type_lists_the_known_ones():
    with pytest.raises(ValueError, match=r"unknown diagram type 'network'; use diagram or homelab"):
        from_dict({"id": "x", "title": "X", "type": "network"})


def test_plain_and_explicit_diagram_types_load():
    for extra in ({}, {"type": "diagram"}):
        d = from_dict({"id": "x", "title": "X", **extra, "nodes": [{"id": "a", "x": 100, "y": 200, "w": 100, "h": 60}]})
        assert isinstance(d, Diagram) and [n.id for n in d.nodes] == ["a"]


def test_homelab_type_calls_the_builder_lazily(monkeypatch):
    seen = {}
    mod = types.ModuleType("spinagram.homelab.builder")

    def from_yaml(data, base_dir=None):
        seen["data"], seen["base"] = data, base_dir
        return Diagram("hl", "Homelab")

    mod.from_yaml = from_yaml
    pkg = types.ModuleType("spinagram.homelab")
    pkg.__path__ = []
    monkeypatch.setitem(sys.modules, "spinagram.homelab", pkg)
    monkeypatch.setitem(sys.modules, "spinagram.homelab.builder", mod)
    d = from_dict({"type": "homelab", "id": "hl"}, base_dir=None)
    assert d.id == "hl" and seen["data"]["type"] == "homelab"


class Counting(Diagram):
    calls: int = 0

    def _expand(self, theme):
        type(self).calls += 1
        if not any(n.id == "derived" for n in self.nodes):  # a real override guards its own work
            self.add("box", "Derived", id="derived", x=100, y=200, w=200, h=80)


def test_expand_hook_runs_once_per_scene_build_and_before_layout():
    Counting.calls = 0
    d = Counting("c", "Counting")
    sc = build_scene(d, Theme.load("default"))
    assert Counting.calls == 1
    assert any(i.id == "derived" for i in sc.items)


def test_expand_through_the_api_precedes_layout():
    Counting.calls = 0
    d = Counting("c2", "Counting")
    sc = scenes([d])[0]
    assert any(i.id == "derived" for i in sc.items)
    assert not d.auto  # the derived node was placed by hand, so no engine ran over it
    assert Counting.calls == 1  # api.scenes and build_scene share one expansion


def test_a_new_theme_expands_again():
    Counting.calls = 0
    d = Counting("c3", "Counting")
    build_scene(d, Theme.load("default"))
    build_scene(d, Theme.load("default"))
    assert Counting.calls == 2


def test_plain_diagram_hook_is_a_no_op():
    d = Diagram("p", "Plain")
    d.add("box", "A", id="a", x=100, y=200, w=100, h=60)
    assert d.expand(Theme.load("default")) is None and [n.id for n in d.nodes] == ["a"]
