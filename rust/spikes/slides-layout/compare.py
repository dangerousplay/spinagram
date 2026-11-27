"""Compare an engine's flat box list with the Chromium reference for one slide.
usage: compare.py <slide> <probe.json>   -> prints one JSON line of metrics"""
import difflib, json, pathlib, re, statistics, sys

root = pathlib.Path(__file__).resolve().parent
slide, probe = sys.argv[1], sys.argv[2]
ref = json.loads((root / "reference" / f"{slide}.boxes.json").read_text())
# table row groups and rows are structural boxes some engines do not expose: not scored
ref = [b for b in ref if b.get("tag") not in ("tr", "thead", "tbody")]
got = json.loads(pathlib.Path(probe).read_text())
skip_ids = {b["id"] for b in json.loads((root / "reference" / f"{slide}.boxes.json").read_text()) if b.get("tag") in ("tr", "thead", "tbody")}
got = [b for b in got if b.get("id") not in skip_ids]

def key(b):
    t = b.get("text")
    return re.sub(r"\s+", "", t) if t else "BOX"

if all("id" in b for b in got):
    gi = {b["id"]: j for j, b in enumerate(got)}
    pairs0 = [(i, gi[b["id"]]) for i, b in enumerate(ref) if b["id"] in gi]
else:
    pairs0 = None
sm = difflib.SequenceMatcher(None, [key(b) for b in ref], [key(b) for b in got], autojunk=False)
pairs = []
for tag, i1, i2, j1, j2 in sm.get_opcodes():
    if tag == "equal":
        pairs += list(zip(range(i1, i2), range(j1, j2)))
    elif tag == "replace" and i2 - i1 == j2 - j1:
        pairs += list(zip(range(i1, i2), range(j1, j2)))
if pairs0 is not None:
    pairs = pairs0
errs, text_err, line_ok, line_n = [], [], 0, 0
for i, j in pairs:
    r, g = ref[i], got[j]
    e = max(abs(r[k] - g[k]) for k in ("x", "y", "w", "h"))
    (text_err if r["text"] else errs).append(e)
    if r["lines"] is not None:
        line_n += 1
        line_ok += r["lines"] == g["lines"]
allp = errs + text_err
def pct(xs, t): return round(100 * sum(1 for x in xs if x <= t) / max(1, len(xs)), 1)
print(json.dumps({
    "slide": slide, "ref_boxes": len(ref), "got_boxes": len(got), "matched": len(pairs),
    "within_2px_pct": pct(allp, 2), "within_8px_pct": pct(allp, 8),
    "median_err_px": round(statistics.median(allp), 2) if allp else None,
    "max_err_px": round(max(allp), 1) if allp else None,
    "text_lines_match": f"{line_ok}/{line_n}",
    "container_within_2px_pct": pct(errs, 2), "text_within_2px_pct": pct(text_err, 2),
}))
