"""Rendered parity (TW3a): the neutral Tailwind deck through our engine with each generator's CSS vs the official Tailwind v4 CSS.
usage: parity.py  -> box diff (px) and mean pixel diff of the native SVG per generator."""
import json, pathlib, re, shutil, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "src"))
from spinagram import slides

root = pathlib.Path(__file__).parent
deck_src = root.parents[2] / "slide-decks" / "tailwind"
tw = root / "official" / "node_modules" / "tailwindcss"
FONT = ":root{--font-sans:'Noto Sans'} html,.font-sans{font-family:'Noto Sans'}\n"

def theme_and_preflight() -> str:
    theme = (tw / "theme.css").read_text()
    theme = re.sub(r"@theme\s+(default\s+)?(inline\s+)?\{", ":root {", theme)
    pre = (tw / "preflight.css").read_text()
    return f"@layer theme, base, components, utilities;\n@layer theme {{ {theme} }}\n@layer base {{ {pre} }}\n"

def properties_block() -> str:
    """The `@layer properties` fallback of the official output (initial values of --tw-* variables): a generator has to emit this."""
    css = (root / "official" / "official-deck.css").read_text()
    m = re.search(r"@layer properties \{.*?\n\}\n", css, re.S)
    return m.group(0) if m else ""

VARIANTS = {
    "official": lambda: (root / "official" / "official-deck.css").read_text() + FONT,
    "ironframe": lambda: theme_and_preflight() + properties_block() + "@layer utilities {\n" + (root / "out" / "ironframe-deck.css").read_text() + "\n}\n" + FONT,
    "encre": lambda: (root / "out" / "encre-deck.css").read_text() + FONT,
    "twrs": lambda: theme_and_preflight() + "@layer utilities {\n" + (root / "out" / "twrs-deck.css").read_text() + "\n}\n" + FONT,
}

def build(name: str, tmp: pathlib.Path):
    d = tmp / name
    shutil.copytree(deck_src, d)
    (d / "tw.css").write_text(VARIANTS[name]())
    return slides.build_ir(d)

def screenshots(ir, outdir):
    from playwright.sync_api import sync_playwright
    paths = {}
    with sync_playwright() as p:
        b = p.chromium.launch(); pg = b.new_page(viewport={"width": 1920, "height": 1080})
        for s in ir["slides"]:
            f = outdir / f"{s['id']}.svg"; f.write_text(slides.render_svg(ir, s["id"]), encoding="utf-8")
            pg.goto(f.as_uri()); png = outdir / f"{s['id']}.png"; pg.screenshot(path=str(png)); paths[s["id"]] = png
        b.close()
    return paths

def mean_diff(a, b):
    from PIL import Image, ImageChops, ImageStat
    x, y = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    return sum(ImageStat.Stat(ImageChops.difference(x, y)).mean) / 3 / 255

def main():
    tmp = pathlib.Path(tempfile.mkdtemp(prefix="twparity-"))
    irs = {n: build(n, tmp) for n in VARIANTS}
    shots = {}
    for n, ir in irs.items():
        (tmp / n / "shots").mkdir(); shots[n] = screenshots(ir, tmp / n / "shots")
    ref = irs["official"]
    print(f"{'generator':10} {'findings':>8} {'nodes':>5} {'max box px':>10} {'boxes>1px':>9} {'mean px diff %':>14}  per slide")
    for n, ir in irs.items():
        if n == "official": continue
        worst, bad, count = 0.0, 0, 0
        for sr, sg in zip(ref["slides"], ir["slides"]):
            g = {x["id"]: x for x in sg["nodes"]}
            for a in sr["nodes"]:
                b = g.get(a["id"])
                count += 1
                if not b: bad += 1; worst = max(worst, 9999); continue
                e = max(abs(a["rect"][k] - b["rect"][k]) for k in "xywh")
                worst = max(worst, e); bad += e > 1
                if e > 1 and "--detail" in sys.argv: print("   ", n, sr["id"], a["id"], [round(a["rect"][k] - b["rect"][k], 1) for k in "xywh"])
        diffs = {sid: mean_diff(shots["official"][sid], shots[n][sid]) for sid in shots["official"]}
        print(f"{n:10} {len(ir['findings']):8} {count:5} {worst:10.1f} {bad:9} {sum(diffs.values())/len(diffs)*100:14.2f}  " + " ".join(f"{k}={v*100:.2f}" for k, v in diffs.items()))
    print("official findings:", len(ref["findings"]), [f["message"][:80] for f in ref["findings"]][:3])

main()
