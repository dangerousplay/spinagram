"""Regenerate rust/spinagram-wasm/tests/golden/homelab/: per example inventory, the inventory as JSON, the resolved
theme (font files named relative to the repo) and the expansion the server gives (PyO3, which the parity harness
holds equal to the Python expansion). Run from the repo root with the core active:

    uv run --all-extras python rust/spinagram-wasm/tests/gen_homelab_golden.py
"""
from __future__ import annotations

import json
from pathlib import Path

import yaml

from spinagram import rust
from spinagram.homelab.blocks import theme_json
from spinagram.theme import Theme

ROOT = Path(__file__).resolve().parents[3]
OUT = Path(__file__).resolve().parent / "golden" / "homelab"
core = rust.core()
assert core is not None, "needs the Rust core"


def rel(path: str | None) -> str | None:
    if path is None:
        return None
    p = Path(path).resolve()
    return str(p.relative_to(ROOT)) if p.is_relative_to(ROOT) else None


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for theme_name in ("homelab", "homelab-light"):
        theme = Theme.load(theme_name)
        t = json.loads(theme_json(theme))
        t["fonts"] = {role: {w: rel(f) for w, f in files.items()} for role, files in t["fonts"].items()}
        t["fallbacks"] = [r for r in map(rel, t["fallbacks"]) if r]
        (OUT / f"{theme_name}.theme.json").write_text(json.dumps(t, indent=1, sort_keys=True) + "\n")
        width = float(theme.get("canvas", "width", default=2400))
        for name in ("small", "reference"):
            inv = yaml.safe_load((ROOT / "examples" / "homelab" / f"{name}.yaml").read_text(encoding="utf-8"))
            inv_json = json.dumps(inv, ensure_ascii=False)
            (OUT / f"{name}.inventory.json").write_text(inv_json + "\n", encoding="utf-8")
            # the server expands with absolute font paths; the browser registers the same files under repo paths
            abs_theme = json.dumps({**t, "fonts": {r: {w: (str(ROOT / f) if f else None) for w, f in fs.items()}
                                                   for r, fs in t["fonts"].items()},
                                    "fallbacks": [str(ROOT / f) for f in t["fallbacks"]]})
            got = json.loads(core.homelab_expand(inv_json, abs_theme, width, False))
            (OUT / f"{name}.{theme_name}.expanded.json").write_text(
                json.dumps(got, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
