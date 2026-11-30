"""Homelab in Rust (homelab-rust H1): a small seeded slice of ``rust/bench/homelab_parity.py --schema`` -- the
inventory loader in the core gives the same results (and the same error text) as the Python reference. The full run
(1,200 cases) is the harness: ``uv run python rust/bench/homelab_parity.py --schema``."""
import importlib.util
import json
import random
import sys
from pathlib import Path

import pytest

from spinagram import rust

ROOT = Path(__file__).resolve().parent.parent
core = rust.core()
pytestmark = pytest.mark.skipif(core is None or not hasattr(core, "homelab_validate"),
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


def test_a_bad_inventory_raises_the_python_message(parity):
    with pytest.raises(ValueError, match=r"homelab inventory: unknown key 'bogus' in the inventory"):
        core.homelab_validate(json.dumps({"bogus": 1}))
