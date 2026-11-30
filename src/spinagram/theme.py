"""Themes: a directory with ``theme.yaml`` and its assets (fonts, icons, logo).

Themes inherit with ``extends: <name or relative path>``; mappings merge deeply and
asset paths stay relative to the theme that declared them.
"""
from __future__ import annotations

import copy
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from spinagram import yamlload

BUILTIN = Path(__file__).resolve().parent / "themes"


def _merge(base: dict, over: dict) -> dict:
    out = copy.deepcopy(base)
    for k, v in over.items():
        if isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = _merge(out[k], v)
        else:
            out[k] = copy.deepcopy(v)
    return out


def _builtin(ref: str | Path) -> Path | None:
    name = str(ref)
    if name in (".", "..") or "/" in name or "\\" in name:
        return None
    d = BUILTIN / name
    return d if (d / "theme.yaml").is_file() else None


ENTRY_POINTS = "spinagram.themes"  # installed theme packages: name = ``pkg`` (its directory) or ``pkg.mod:ATTR``


def _is_name(ref: str) -> bool:
    """A bare theme name (``brand``), not a path (``./brand``, ``~/brand``, ``/abs/brand``)."""
    return ref not in (".", "..", "") and not any(c in ref for c in "/\\") and not ref.startswith("~")


def _entry_point(name: str) -> tuple[Path | None, str]:
    """The directory the ``spinagram.themes`` entry point ``name`` names, and how it reads in the search list."""
    import importlib.metadata
    import types

    where = f"entry point {name!r} in group {ENTRY_POINTS!r}"
    ep = next((e for e in importlib.metadata.entry_points(group=ENTRY_POINTS) if e.name == name), None)
    if ep is None:
        return None, f"{where} (none installed)"
    try:
        obj = ep.load()
    except Exception as exc:  # noqa: BLE001 — a broken package is listed, not fatal: the search goes on
        return None, f"{where} (failed to load: {exc})"
    if isinstance(obj, types.ModuleType):  # ``pkg``: the package directory
        d = Path(obj.__file__).parent if getattr(obj, "__file__", None) else Path(list(obj.__path__)[0])
    else:  # ``pkg.mod:ATTR``: the path in ATTR
        d = Path(obj).expanduser()
    if (d / "theme.yaml").is_file():
        return d, where
    return None, f"{where} → {d} (no theme.yaml)"


def _resolve_dir(ref: str | Path, relative_to: Path | None = None) -> Path:
    """A theme directory for ``ref``, searched in order (THM-01): built-in → a path (absolute, ``~``, relative to
    the extending theme, then to the working directory) → each ``SPINAGRAM_THEME_PATH`` directory holding
    ``<name>/theme.yaml`` → the ``spinagram.themes`` entry point ``<name>``. Not found: ``FileNotFoundError``
    listing every place searched."""
    name = str(ref)
    searched: list[str] = []
    is_name = _is_name(name)
    if is_name:
        if _builtin(name):
            return _builtin(name)
        names = sorted(x.name for x in BUILTIN.iterdir() if (x / "theme.yaml").is_file())
        searched.append(f"built-in themes ({', '.join(names)})")
    p = Path(name).expanduser()
    tries = [(relative_to / p, " (relative to the extending theme)")] if not p.is_absolute() and relative_to else []
    for cand, note in tries + [(p if p.is_absolute() else Path.cwd() / p, "")]:
        if (cand / "theme.yaml").is_file():
            return cand.resolve()
        searched.append(f"{cand}{note}")
    if is_name:
        for entry in [e for e in os.environ.get("SPINAGRAM_THEME_PATH", "").split(os.pathsep) if e]:
            d = Path(entry).expanduser()
            if not d.is_dir():
                searched.append(f"{d} (SPINAGRAM_THEME_PATH; directory missing, skipped)")
                continue
            if (d / name / "theme.yaml").is_file():
                return (d / name).resolve()
            searched.append(f"{d / name} (SPINAGRAM_THEME_PATH)")
        found, where = _entry_point(name)
        if found is not None:
            return found.resolve()
        searched.append(where)
    raise FileNotFoundError(f"theme {name!r} not found; searched, in order:\n" +
                            "\n".join(f"  {k}. {s}" for k, s in enumerate(searched, 1)))


def _absolutize(data: dict, root: Path) -> dict:
    """Turn asset paths declared in this theme file into absolute paths."""
    data = copy.deepcopy(data)
    for role in (data.get("fonts") or {}).values():
        if isinstance(role, dict) and role.get("files"):
            role["files"] = {k: str((root / v).resolve()) for k, v in role["files"].items()}
    icons = data.get("icons") or {}
    if icons.get("pack_files"):
        icons["pack_files"] = [str((root / f).resolve()) for f in icons["pack_files"]]
    dirs = icons.get("dir")
    if dirs:
        icons["dirs"] = [str((root / d).resolve()) for d in (dirs if isinstance(dirs, list) else [dirs])]
    footer = (data.get("chrome") or {}).get("footer") or {}
    if footer.get("logo"):
        footer["logo"] = str((root / footer["logo"]).resolve())
    deck = data.get("deck") or {}
    for key in ("logo", "logo_negative"):
        if deck.get(key):
            deck[key] = str((root / deck[key]).resolve())
    return data


def _load_raw(ref: str | Path, relative_to: Path | None = None, seen: set[Path] | None = None) -> dict:
    root = _resolve_dir(ref, relative_to)
    seen = seen or set()
    if root in seen:
        raise ValueError(f"theme inheritance cycle at {root}")
    seen.add(root)
    raw = yamlload.load_file(root / "theme.yaml") or {}
    own = _absolutize(raw, root)
    parent = raw.get("extends")
    if parent:
        base = _load_raw(parent, root, seen)
        # icon search path accumulates: child first, then parent
        child_dirs = (own.get("icons") or {}).get("dirs") or []
        parent_dirs = (base.get("icons") or {}).get("dirs") or []
        base_css = list(base.get("_css") or [])
        own = _merge(base, own)
        own.setdefault("icons", {})["dirs"] = child_dirs + [d for d in parent_dirs if d not in child_dirs]
    else:
        base_css = []
    own["_css"] = base_css + ([str(root / "theme.css")] if (root / "theme.css").exists() else [])
    own["_root"] = str(root)
    return own


def _check_glyph_map(raw: dict, name: str) -> None:
    """``text.glyph_map`` maps single characters to replacement strings (GLM-04)."""
    gm = (raw.get("text") or {}).get("glyph_map")
    if gm is None:
        return
    if not isinstance(gm, dict):
        raise ValueError(f"theme {name!r}: text.glyph_map must be a mapping of characters, got {gm!r}")
    for k, v in gm.items():
        if not (isinstance(k, str) and len(k) == 1):
            raise ValueError(f"theme {name!r}: text.glyph_map key {k!r} is not a single character")
        if not isinstance(v, str):
            raise ValueError(f"theme {name!r}: text.glyph_map value for {k!r} must be a string, got {v!r}")


@dataclass
class FontRef:
    family: str
    weight: int = 400
    italic: bool = False
    size: float = 16
    file: Path | None = None
    fallback: str = "sans-serif"
    figma_style: str = "Regular"

    def with_size(self, size: float) -> "FontRef":
        return FontRef(self.family, self.weight, self.italic, size, self.file, self.fallback, self.figma_style)


_PREFERRED: dict[str, "Theme"] = {}  # preferred themes of diagrams (Theme.for_diagram), by ref


@dataclass
class Theme:
    data: dict[str, Any]
    root: Path
    _icon_cache: dict = field(default_factory=dict)
    implicit: bool = False  # loaded without a ref or SPINAGRAM_THEME: a diagram's preferred theme may replace it

    @classmethod
    def load(cls, ref: str | Path | None = None) -> "Theme":
        implicit = not ref and not os.environ.get("SPINAGRAM_THEME")
        ref = ref or os.environ.get("SPINAGRAM_THEME") or "default"
        raw = _load_raw(ref)
        _check_glyph_map(raw, Path(raw["_root"]).name)
        return cls(raw, Path(raw["_root"]), implicit=implicit)

    def for_diagram(self, diagram: Any) -> "Theme":
        """The theme ``diagram`` renders with: its :meth:`~spinagram.Diagram.preferred_theme` when this theme was not
        chosen (no ref, no ``SPINAGRAM_THEME``), else this theme. Preferred themes are loaded once per process."""
        ref = diagram.preferred_theme() if self.implicit else None
        if not ref:
            return self
        if ref not in _PREFERRED:
            _PREFERRED[ref] = Theme.load(ref)
        return _PREFERRED[ref]

    def stylesheets(self) -> list[Path]:
        """``theme.css`` files of the theme and the themes it extends, base first."""
        return [Path(p) for p in self.data.get("_css") or []]

    # tokens -------------------------------------------------------------------
    def get(self, *path: str, default: Any = None) -> Any:
        cur: Any = self.data
        for k in path:
            if not isinstance(cur, dict) or k not in cur:
                return default
            cur = cur[k]
        return cur

    def color(self, value: str | None, default: str = "#000000") -> str:
        """Hex passthrough, or a token name from ``colors``."""
        if not value:
            return default
        v = str(value)
        if v.startswith("#"):
            return v.upper()
        colors = self.data.get("colors") or {}
        seen = set()
        while v in colors and v not in seen:  # tokens may point at tokens
            seen.add(v)
            v = str(colors[v])
            if v.startswith("#"):
                return v.upper()
        if v.lower() in {"white", "black"}:
            return "#FFFFFF" if v.lower() == "white" else "#000000"
        raise KeyError(f"unknown colour token {value!r} in theme {self.data.get('name')}")

    def style_key(self, group: str, name: str | None) -> str | None:
        """Apply ``aliases.<group>`` (e.g. legacy names) to a style name."""
        if name is None:
            return None
        return (self.get("aliases", group) or {}).get(name, name)

    def node_style(self, name: str | None) -> dict[str, Any]:
        styles = self.get("styles", "node") or {}
        key = self.style_key("node", name) or "default"
        if key not in styles:
            raise KeyError(f"unknown node style {name!r}; theme has {sorted(styles)}")
        s = dict(styles[key])
        return {"fill": self.color(s.get("fill")), "stroke": self.color(s.get("stroke")),
                "title": self.color(s.get("title")), "body": self.color(s.get("body")),
                "tone": s.get("tone", "light")}

    def _named(self, group: str, name: str | None, fallback: str = "default") -> str:
        styles = self.get("styles", group) or {}
        key = self.style_key(group, name) or fallback
        if key in styles:
            v = styles[key]
            return self.color(v if isinstance(v, str) else v.get("color"))
        return self.color(key)  # token or hex

    def edge_color(self, name: str | None) -> str:
        return self._named("edge", name, self.get("defaults", "edge", "color", default="default"))

    def legend_color(self, name: str | None) -> str:
        return self._named("legend", name)

    def zone_style(self, name: str | None) -> dict[str, str]:
        zones = self.get("styles", "zone") or {}
        key = self.style_key("zone", name) or "soft"
        z = zones.get(key) or {"fill": key, "label": "text-muted"}
        fill = z.get("fill", "none")
        out = {"fill": None if fill in (None, "none") else self.color(fill), "label": self.color(z["label"])}
        # optional group outline (AWS-style: dashed AZ, solid VPC/Region) and corner icon
        out["stroke"] = self.color(z["stroke"]) if z.get("stroke") else None
        out["stroke_width"] = z.get("stroke_width", 2 if z.get("stroke") else 0)
        out["dashed"] = bool(z.get("dashed", False))
        out["dash"] = z.get("dash")  # solid | dashed | dotted | [pattern]
        out["header"] = z.get("header")  # padding, icon_size, inset, strip, upper
        out["icon"] = z.get("icon")
        out["radius"] = z.get("radius")
        out["opacity"] = z.get("opacity")
        out["upper"] = z.get("upper", True)
        return out

    def defaults(self, group: str) -> dict[str, Any]:
        return dict(self.get("defaults", group) or {})

    # fonts --------------------------------------------------------------------
    def font(self, role: str, weight: int = 400, size: float = 16, italic: bool = False) -> FontRef:
        spec = self.get("fonts", role) or self.get("fonts", "body") or {"family": "sans-serif"}
        files = spec.get("files") or {}
        key = f"{weight}{'italic' if italic else ''}"
        path = files.get(key) or files.get(str(weight))
        if path is None and files:  # nearest weight with the same slant
            same = [k for k in files if k.endswith("italic") == italic] or list(files)
            near = min(same, key=lambda k: abs(int("".join(c for c in k if c.isdigit()) or 400) - weight))
            path = files[near]
        figma = spec.get("figma") or {}
        style = figma.get(str(weight)) or ("Bold" if weight >= 600 else "Regular")
        if italic:
            style = f"{style} Italic" if style != "Regular" else "Italic"
        return FontRef(family=spec["family"], weight=weight, italic=italic, size=size,
                       file=Path(path) if path and Path(path).exists() else None,
                       fallback=spec.get("fallback", "sans-serif"), figma_style=style)

    # icons --------------------------------------------------------------------
    def icon(self, name: str | None, tone: str = "light", base_dir: Path | None = None) -> Path | None:
        """Resolve an icon: ``concept:<name>`` (the first available entry of ``icons.fallback.<name>``),
        ``pack:name`` (icon packs, see :mod:`spinagram.icons`), a theme alias (``icons.alias: {ec2: aws:ec2}``),
        a path relative to the spec, or a name in the theme's icon dirs. While ``icon_trace`` is a dict, every
        resolution is recorded there as ``name → (ref, source)`` (source: official, theme or fallback:<n>)."""
        if not name:
            return None
        if name.startswith("concept:"):
            chain = ((self.data.get("icons") or {}).get("fallback") or {}).get(name[len("concept:"):]) or []
            for k, ref in enumerate(chain):
                found = self._icon(ref, tone, base_dir)
                if found is not None:
                    self._trace(name, ref, self._source(ref) if k == 0 else f"fallback:{k}")
                    return found
            self._trace(name, None, "missing")
            return None
        found = self._icon(name, tone, base_dir)
        self._trace(name, ((self.data.get("icons") or {}).get("alias") or {}).get(name, name),
                    self._source(name) if found is not None else "missing")
        return found

    def _source(self, name: str) -> str:
        """official: an icon pack reference; theme: a theme alias, path or icon dir."""
        if ((self.data.get("icons") or {}).get("alias") or {}).get(name):
            return "theme"
        return "official" if re.match(r"^[a-z0-9][a-z0-9_-]*:[^/\\]", name) else "theme"

    def _trace(self, name: str, ref: str | None, source: str) -> None:
        if getattr(self, "icon_trace", None) is not None:
            self.icon_trace.setdefault(name, (ref, source))

    def _icon(self, name: str | None, tone: str = "light", base_dir: Path | None = None) -> Path | None:
        if not name:
            return None
        key = (name, tone, str(base_dir))
        if key in self._icon_cache:
            return self._icon_cache[key]
        found = None
        alias = ((self.data.get("icons") or {}).get("alias") or {}).get(name)
        ref = alias or name
        direct = Path(ref)
        if re.match(r"^[a-z0-9][a-z0-9_-]*:[^/\\]", ref):
            from .icons import resolve

            if ref.split(":", 1)[0] not in self.icon_packs():
                self._packs = None  # a pack registered after this theme loaded (long-running `serve`)
            found = resolve(ref, tone, packs=self.icon_packs())
            self._icon_cache[key] = found
            return found
        if not direct.suffix:  # bare name: the theme's packs first (icons.packs), then its icon dirs
            from .icons import resolve

            for pack in (self.data.get("icons") or {}).get("packs") or []:
                found = resolve(f"{pack}:{ref}", tone, packs=self.icon_packs())
                if found is not None:
                    self._icon_cache[key] = found
                    return found
        name = ref
        if direct.suffix and base_dir is not None and (base_dir / direct).exists():
            found = (base_dir / direct).resolve()
        elif direct.suffix and direct.is_absolute() and direct.exists():
            found = direct
        else:
            icons = self.data.get("icons") or {}
            variant = (icons.get("variants") or {}).get(tone, tone)
            patterns = icons.get("pattern") or "{name}.svg"
            patterns = patterns if isinstance(patterns, list) else [patterns]
            for d in icons.get("dirs") or []:
                for pat in patterns:
                    p = Path(d) / pat.format(name=name, variant=variant)
                    if p.exists():
                        found = p
                        break
                if found:
                    break
        if found is not None and found.suffix.lower() == ".png":
            from .vectorize import maybe  # PNG → faithful SVG twin (cached), else the PNG itself

            found = maybe(found, (self.data.get("icons") or {}).get("vectorize"))
        self._icon_cache[key] = found
        return found

    def icon_packs(self):
        """Icon packs seen by this theme: ``icons.pack_files`` shipped with it are defaults; built-in,
        user, project and ``$SPINAGRAM_ICON_PACKS`` registries override them (e.g. to pin another version)."""
        if getattr(self, "_packs", None) is None:
            from .icons import _load_file, registry

            packs = {}
            for f in (self.data.get("icons") or {}).get("pack_files") or []:
                if Path(f).exists():
                    packs.update(_load_file(Path(f), "theme"))
            packs.update(registry())
            self._packs = packs
        return self._packs

    @property
    def canvas(self) -> tuple[float, float]:
        c = self.data.get("canvas") or {}
        return float(c.get("width", 1920)), float(c.get("height", 1080))
