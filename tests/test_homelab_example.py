"""The reference homelab example (HLB-01..17, HLB-40): YAML and Python agree, check-clean, deterministic, fast."""
from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import time
from pathlib import Path

import pytest

from spinagram import Homelab, Theme, rust, scene_json, scenes
from spinagram.api import render
from spinagram.qa import check
from spinagram.yaml_io import load

EX = Path(__file__).parent.parent / "examples" / "homelab"
CONTENT_ONLY = ("icon-missing", "low-contrast")  # missing packs offline; two dark-only icons of the reference


@pytest.fixture(scope="module")
def yaml_lab():
    [d] = load(EX / "reference.yaml")
    return d


@pytest.fixture(scope="module")
def py_lab():
    [d] = load(EX / "reference.py")
    return d


def test_both_front_ends_build_the_same_diagram(yaml_lab, py_lab):
    assert isinstance(yaml_lab, Homelab) and isinstance(py_lab, Homelab)
    assert yaml_lab.lab == py_lab.lab
    a, b = scenes([yaml_lab])[0], scenes([py_lab])[0]
    assert scene_json.dumps(a) == scene_json.dumps(b)


@pytest.mark.parametrize("name", ["reference.yaml", "small.yaml", "multi.yaml"])
@pytest.mark.parametrize("theme", ["homelab", "homelab-light"])
def test_check_clean(name, theme):
    [d] = load(EX / name)
    sc = scenes([d], Theme.load(theme))[0]
    assert [(i.item, i.kind, i.detail) for i in check(sc) if i.kind not in CONTENT_ONLY] == []


def test_small_lab_differs_from_the_reference():
    [d] = load(EX / "small.yaml")
    sc = scenes([d])[0]
    ids = {getattr(i, "id", "") for i in sc.items}
    assert "hl-isp" in ids and "hl-card-isp" not in ids  # the stub ONT: a small box, no port row
    assert "hl-panel-forwards" not in ids and not any(i.startswith("hl-flow") for i in ids)
    assert sum(1 for i in ids if i.startswith("hl-port-core-") and i.count("-") == 3) == 28  # 24 + 4 jacks
    assert sc.width > 2400  # the wide switch widened the canvas


def test_every_section_is_present(yaml_lab):
    sc = scenes([yaml_lab])[0]
    ids = {getattr(i, "id", "") for i in sc.items}
    for prefix in ("hl-title", "hl-panel-networks", "hl-panel-legend", "hl-internet", "hl-remote", "hl-cloud-0",
                   "hl-panel-forwards", "hl-card-isp", "hl-card-firewall", "hl-card-switch-switch",
                   "hl-card-device-madcat", "hl-card-device-ap", "hl-ssids-ap", "hl-card-server-terra",
                   "hl-guest-terra-133", "hl-pool-terra-133-0", "hl-zone-terra-0", "hl-chip-terra-154"):
        assert any(i.startswith(prefix) for i in ids), prefix
    texts = {getattr(i, "id", ""): i for i in sc.items}
    assert "redacted.com" in str(texts["hl-chip-terra-154-app0-host"].block.lines)  # redacted by default


def test_svg_is_identical_across_hash_seeds(tmp_path):
    code = ("import sys,hashlib; from pathlib import Path; from spinagram.yaml_io import load; from spinagram import scenes; "
            "from spinagram.backends.svg import to_svg; [d]=load(Path(sys.argv[1])); "
            "print(hashlib.sha256(to_svg(scenes([d])[0]).encode()).hexdigest())")
    outs = {subprocess.run([sys.executable, "-c", code, str(EX / "reference.yaml")], capture_output=True, text=True,
                           check=True, env={**os.environ, "PYTHONHASHSEED": str(s)}).stdout.strip() for s in range(10)}
    assert len(outs) == 1


@pytest.mark.skipif(rust.core() is None, reason="the PNG budget is for resvg; without the core PNG needs Chromium")
def test_render_budget(tmp_path, yaml_lab):
    t = time.perf_counter()
    render([yaml_lab], tmp_path, formats=["svg", "png"])
    took = time.perf_counter() - t
    assert took < 3 * (3 if os.environ.get("CI") else 1), f"svg + png took {took:.1f} s"
    png = next(tmp_path.glob("*.png")).read_bytes()
    assert hashlib.sha256(png).hexdigest()  # rendered
