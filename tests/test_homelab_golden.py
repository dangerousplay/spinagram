"""Golden SVG hashes of every example, captured before the homelab engine changes (HLB-41, lesson L-003).

Run ``python tests/test_homelab_golden.py`` (with ``SPINAGRAM_RUST=0`` for the Python manifest, ``SPINAGRAM_OFFLINE=1`` and an empty ``SPINAGRAM_CACHE``) to print the
current hashes as JSON; the test compares them to ``fixtures/homelab/pre_golden.json`` in both modes.
"""
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
MANIFEST = HERE / "fixtures" / "homelab" / "pre_golden.json"


def current_hashes() -> dict:
    from example_scenes import example_diagrams, example_scenes

    from spinagram.backends.svg import to_svg

    out = {}
    for d, sc in zip(example_diagrams(), example_scenes()):
        key = f"{d.__dict__.get('_source')}::{d.id}"
        assert key not in out, key
        out[key] = hashlib.sha256(to_svg(sc).encode()).hexdigest()
    return dict(sorted(out.items()))


@pytest.mark.parametrize("mode", ["rust", "python"])
def test_examples_render_as_before(mode, tmp_path):
    # offline with an empty icon cache, like every test (conftest), so no pack on this machine changes a hash
    env = dict(os.environ, SPINAGRAM_RUST="1" if mode == "rust" else "0", PYTHONPATH=str(HERE),
               SPINAGRAM_CACHE=str(tmp_path / "icons"), SPINAGRAM_OFFLINE="1")
    r = subprocess.run([sys.executable, str(Path(__file__).resolve())], capture_output=True, text=True, env=env,
                       cwd=HERE.parent, check=True)
    got = json.loads(r.stdout)
    want = json.loads(MANIFEST.read_text())[mode]
    assert set(want) <= set(got), sorted(set(want) - set(got))  # no example went missing
    # examples that existed before the homelab feature render byte-identical; newer examples have their own tests
    assert {k: got[k] for k in want} == want


if __name__ == "__main__":
    print(json.dumps(current_hashes(), indent=1))
