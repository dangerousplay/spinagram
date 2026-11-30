"""Plan goldens (homelab-rust H0): ``plan_json`` of every example inventory, the reference the Rust packer must
reproduce. With the core active (text measured by Rust). ``UPDATE_GOLDEN=1`` rewrites them."""
import json
import os
from pathlib import Path

import pytest
import yaml

from spinagram import rust

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
GOLDEN = HERE / "fixtures" / "homelab" / "plans"
EXAMPLES = sorted((ROOT / "examples" / "homelab").glob("*.yaml"))


def plan_of(path: Path) -> dict:
    from spinagram.homelab import blocks as B
    from spinagram.homelab.inventory import load
    from spinagram.homelab.place import plan, plan_json
    from spinagram.theme import Theme

    theme = Theme.load("homelab")
    lab = load(yaml.safe_load(path.read_text(encoding="utf-8")))
    ctx = B.Ctx.make(None, theme, lab)
    return plan_json(plan(lab, ctx, float(theme.get("canvas", "width", default=2400))))


def dumps(data: dict) -> str:
    return json.dumps(data, indent=1, sort_keys=True, ensure_ascii=False) + "\n"


@pytest.mark.skipif(rust.core() is None, reason="goldens are measured with the Rust core")
@pytest.mark.parametrize("path", EXAMPLES, ids=lambda p: p.stem)
def test_plan_matches_golden(path):
    got = dumps(plan_of(path))
    dst = GOLDEN / f"{path.stem}.json"
    if os.environ.get("UPDATE_GOLDEN"):
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(got, encoding="utf-8")
    assert dst.exists(), f"missing golden {dst}; run with UPDATE_GOLDEN=1"
    assert got == dst.read_text(encoding="utf-8")
