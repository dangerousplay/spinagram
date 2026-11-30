"""The HTML page writer in Rust (``spinagram-core::html``, homelab-rust H4) gives the same bytes as the Python one."""
import pytest

from spinagram import rust
from spinagram.backends import html

core = rust.core()
pytestmark = pytest.mark.skipif(core is None or not hasattr(core, "html_page"), reason="needs the Rust core")

SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="10" height="10"/></svg>'
SERVICES = [
    {"name": "Grafana", "host": "grafana.example.com", "url": "https://grafana.example.com", "guest": "CT 101 · Monitoring",
     "server": "pve", "vlan": "VLAN 20 · LAN", "target": "hl-guest-pve-101"},
    {"name": "Odd </script> \"quotes\" 'single' & <tags>", "host": None, "url": None, "guest": "ns · ü ñ 日本",
     "server": "s", "vlan": None, "target": "t\u0001\u007f "},
]


@pytest.mark.parametrize("title", ["home-self-hosted", "A & B <c> \"d\" 'e'", "ünïcødé"])
@pytest.mark.parametrize("background", ["#0b0f15", "#ffffff", "#F6F8FA", "white", "#abc", "#zzzzzz", ""])
@pytest.mark.parametrize("services", [[], SERVICES], ids=["none", "services"])
def test_page_matches_python(title, background, services):
    if background == "#zzzzzz":  # int(..., 16) raises in Python; the page never sees it
        return
    want = html._page(SVG, title, background, services)
    got = core.html_page(SVG, title, background, html.json.dumps(services))
    assert got == want


def test_example_pages_match(tmp_path):
    from example_scenes import example_scenes

    for sc in example_scenes()[:12]:
        svg = html.to_svg(sc)
        services = (sc.data.get("homelab") or {}).get("services") or []
        title = sc.title or sc.id
        assert core.html_page(svg, title, str(sc.background), html.json.dumps(services)) == \
            html._page(svg, title, str(sc.background), services), sc.id
