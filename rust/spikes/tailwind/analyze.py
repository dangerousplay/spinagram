"""Candidate coverage: class -> declared property names, official Tailwind v4 CSS vs a generator's CSS (TW3a spike).
usage: analyze.py <corpus> -> prints a table row per generator."""
import re, sys, pathlib, tinycss2

root = pathlib.Path(__file__).parent
CLS = re.compile(r"\.((?:\\.|[A-Za-z0-9_-])+)")

def unescape(s): return re.sub(r"\\(.)", r"\1", s)

def walk(nodes, out, classes=()):
    for n in nodes:
        if n.type == "qualified-rule":
            sel = tinycss2.serialize(n.prelude)
            cl = classes if ("&" in sel and classes) else (tuple(unescape(m) for m in CLS.findall(sel)) or classes)
            props = set()
            for item in tinycss2.parse_blocks_contents(n.content, skip_whitespace=True, skip_comments=True):
                if item.type == "declaration" and not item.name.startswith("--"):
                    props.add(item.name)
                elif item.type in ("qualified-rule", "at-rule"):
                    walk([item], out, cl)
            for c in cl:
                out.setdefault(c, set()).update(props)
        elif n.type == "at-rule" and n.content is not None:
            if n.lower_at_keyword in ("layer", "media", "supports", "container"):
                walk(tinycss2.parse_rule_list(n.content, skip_whitespace=True, skip_comments=True), out, classes)
            elif classes:  # nested at-rule inside a class rule (@media (hover:hover) {...})
                inner = set()
                for item in tinycss2.parse_blocks_contents(n.content, skip_whitespace=True, skip_comments=True):
                    if item.type == "declaration" and not item.name.startswith("--"):
                        inner.add(item.name)
                    elif item.type in ("qualified-rule", "at-rule"):
                        walk([item], out, classes)
                for c in classes:
                    out.setdefault(c, set()).update(inner)

def table(path):
    out = {}
    walk(tinycss2.parse_stylesheet(pathlib.Path(path).read_text(), skip_whitespace=True, skip_comments=True), out)
    return out

def main(corpus):
    classes = (root / "corpus" / f"{corpus}.txt").read_text().split()
    ref = table(root / "official" / f"official-{corpus}.css")
    valid = [c for c in classes if c in ref]
    print(f"corpus {corpus}: {len(classes)} candidates, {len(valid)} valid in official Tailwind 4.3.5")
    for g in ("encre", "ironframe", "twrs"):
        got = table(root / "out" / f"{g}-{corpus}.css")
        same = [c for c in valid if c in got and got[c] == ref[c]]
        wrong = [c for c in valid if c in got and got[c] != ref[c]]
        miss = [c for c in valid if c not in got]
        extra = [c for c in classes if c in got and c not in ref]
        print(f"{g:10} exact {len(same)/len(valid)*100:5.1f}%  wrong {len(wrong):3}  missing {len(miss):3}  extra {len(extra):3}")
        if "-v" in sys.argv:
            print("   missing:", " ".join(miss[:60])); print("   wrong:", " ".join(f"{c}:{sorted(got[c]^ref[c])}" for c in wrong[:25]))

main(sys.argv[1])
