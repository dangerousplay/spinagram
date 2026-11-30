"""Homelab in Rust (homelab-rust H1, H2): a small seeded slice of ``rust/bench/homelab_parity.py`` -- the inventory
loader and the packer in the core give the same results (and the same error text) as the Python reference. The full
runs (1,200 schema cases, 2,000 plans) are the harness: ``uv run python rust/bench/homelab_parity.py --schema --plan``."""
import importlib.util
import json
import random
import sys
from pathlib import Path

import pytest

from spinagram import rust

ROOT = Path(__file__).resolve().parent.parent
core = rust.core()
pytestmark = pytest.mark.skipif(core is None or not hasattr(core, "homelab_plan"),
                                reason="needs the Rust core with the homelab functions")


@pytest.fixture(scope="module")
def parity():
    spec = importlib.util.spec_from_file_location("homelab_parity", ROOT / "rust" / "bench" / "homelab_parity.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules["homelab_parity"] = mod
    spec.loader.exec_module(mod)
    return mod


def check(tally):
    assert tally.first is None, tally.first
    assert tally.same == tally.total > 0


def test_examples_load_the_same(parity):
    t = parity.Tally("schema")
    for p in parity.EXAMPLES:
        d = parity.example_data(p)
        t.add(p.name, parity.py_load(d), parity.rs_load(d))
    check(t)


def test_random_inventories_and_mutations_load_the_same(parity):
    rng = random.Random(7)
    t = parity.Tally("schema")
    for i in range(60):
        lab = json.loads(json.dumps(parity.gen_lab(rng)))
        t.add(f"random {i}", parity.py_load(lab), parity.rs_load(lab))
        m = parity.mutate(rng, lab)
        t.add(f"random {i} mutated", parity.py_load(m), parity.rs_load(m))
    check(t)


def test_examples_plan_the_same(parity):
    t = parity.Tally("plan")
    theme, theme_json, width = parity.theme_of("homelab")
    for p in parity.EXAMPLES:
        d = parity.example_data(p)
        for un in (False, True):
            t.add(p.name, parity.py_plan(d, theme, width, un), parity.rs_plan(d, theme_json, width, un))
    check(t)


def test_random_inventories_plan_the_same(parity):
    rng = random.Random(11)
    t = parity.Tally("plan")
    theme, theme_json, width = parity.theme_of("homelab")
    for i in range(60):
        lab = json.loads(json.dumps(parity.gen_lab(rng)))
        w = rng.choice([width, 1400.0, 3200.0])
        t.add(f"random {i}", parity.py_plan(lab, theme, w, i % 2 == 0), parity.rs_plan(lab, theme_json, w, i % 2 == 0))
    check(t)


def test_a_bad_inventory_raises_the_python_message(parity):
    with pytest.raises(ValueError, match=r"homelab inventory: unknown key 'bogus' in the inventory"):
        core.homelab_validate(json.dumps({"bogus": 1}))


def test_examples_expand_the_same(parity):
    t = parity.Tally("model")
    for p in parity.EXAMPLES:
        d = parity.example_data(p)
        for name in ("homelab", "homelab-light"):
            _, theme_json, width = parity.theme_of(name)
            t.add(f"{p.name} {name}", parity.py_model(d, name, False), parity.rs_model(d, theme_json, width, False))
    check(t)


def test_random_inventories_expand_the_same(parity):
    rng = random.Random(13)
    t = parity.Tally("model")
    _, theme_json, width = parity.theme_of("homelab")
    for i in range(25):
        lab = json.loads(json.dumps(parity.gen_lab(rng)))
        un = i % 3 == 0
        t.add(f"random {i}", parity.py_model(lab, "homelab", un), parity.rs_model(lab, theme_json, width, un))
    check(t)
