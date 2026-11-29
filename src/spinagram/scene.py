"""Backend-neutral scene: absolute geometry, hex colours, resolved fonts, wrapped text.

Backends read only these types. Items are drawn in list order (back to front).
"""
from __future__ import annotations

from dataclasses import dataclass, field, replace
from pathlib import Path

from .theme import FontRef

Point = tuple[float, float]


@dataclass
class Run:
    """A piece of a line drawn with one font (glyph fallback)."""
    text: str
    font: FontRef


@dataclass
class TextBlock:
    lines: list[str]            # wrapped for the box width (SVG, Figma)
    paragraphs: list[str]       # source text (PowerPoint reflows it natively)
    font: FontRef
    color: str
    leading: float              # line height in px
    runs: list[list[Run]] | None = None  # per line, when some characters fall back to another font

    @property
    def height(self) -> float:
        return len(self.lines) * self.leading

    def baseline_offset(self) -> float:
        """First baseline measured from the top of the block."""
        return (self.leading - self.font.size) / 2 + self.font.size * 0.8


@dataclass
class Label:
    """Text inside a shape: blocks stacked and centred vertically in ``box``."""
    blocks: list[TextBlock]
    box: tuple[float, float, float, float]   # x, y, w, h of the text area
    align: str = "left"                       # left | center
    gap: float = 10                           # space between blocks
    valign: str = "middle"

    def place(self) -> list[tuple[TextBlock, float, float]]:
        """(block, x, top) for each block, honouring align/valign."""
        x, y, w, h = self.box
        total = sum(b.height for b in self.blocks) + self.gap * max(0, len(self.blocks) - 1)
        top = y + (h - total) / 2 if self.valign == "middle" else y
        out = []
        for b in self.blocks:
            bx = x + w / 2 if self.align == "center" else x
            out.append((b, bx, top))
            top += b.height + self.gap
        return out


@dataclass
class Icon:
    path: Path
    x: float
    y: float
    size: float                # height (and width when ``w`` is unset: square)
    w: float | None = None     # width for icons that are not square (wordmarks)

    @property
    def width(self) -> float:
        return self.w if self.w is not None else self.size

    @property
    def mime(self) -> str:
        return {".svg": "image/svg+xml", ".png": "image/png", ".jpg": "image/jpeg",
                ".jpeg": "image/jpeg"}.get(self.path.suffix.lower(), "image/png")


_MIDPOINT_KINDS = frozenset({"decision", "merge", "choice", "connector", "initial", "final", "flow_final",
                             "history", "deep_history"})  # outline touches the box only at side midpoints


@dataclass
class Shape:
    id: str
    kind: str                  # rect | diamond | pill
    x: float
    y: float
    w: float
    h: float
    fill: str | None
    stroke: str | None = None
    stroke_width: float = 0
    radius: float = 0
    dashed: bool = False
    opacity: float = 1.0
    label: Label | None = None
    icon: Icon | None = None
    role: str = "node"         # node | zone | pill | swatch | chrome
    parts: list | None = None  # symbol geometry (``shapes.Part``) for flow/activity/state kinds
    dash: list[float] | None = None    # explicit dash pattern (CSS stroke-dasharray); None = default dash
    shadow: tuple | None = None        # (dx, dy, blur, colour, alpha) drop shadow (CSS box-shadow)
    fill_opacity: float = 1.0          # alpha of the fill only (CSS fill-opacity)
    cap: str | None = None             # stroke line cap: None (butt) | round (dotted outlines)
    tab: tuple[float, float] | None = None  # folder cards: (tab width, tab height); top anchors past the tab sit lower
    href: str | None = None            # link target (http, https, mailto or relative); None: not a link
    href: str | None = None            # link target (http, https, mailto or relative); None: not a link

    def anchor(self, side: str, frac: float = 0.5) -> Point:
        x, y, w, h = self.x, self.y, self.w, self.h
        if self.kind == "diamond" or self.kind in _MIDPOINT_KINDS:
            pts = {"top": (x + w / 2, y), "bottom": (x + w / 2, y + h), "left": (x, y + h / 2),
                   "right": (x + w, y + h / 2)}
            return pts.get(side, (x + w / 2, y + h / 2))
        if self.kind == "cloud" and side in ("left", "right", "top", "bottom"):  # on the outline, not the box
            from .shapes import cloud_edge

            pos = y + h * frac if side in ("left", "right") else x + w * frac
            e = cloud_edge(x, y, w, h, side, pos)
            if e is not None:
                return (e, pos) if side in ("left", "right") else (pos, e)
        if self.tab is not None and side == "top" and w * frac > self.tab[0]:  # folder body, right of the tab
            return (x + w * frac, y + self.tab[1])
        return {"top": (x + w * frac, y), "bottom": (x + w * frac, y + h), "left": (x, y + h * frac),
                "right": (x + w, y + h * frac)}.get(side, (x + w / 2, y + h / 2))


@dataclass
class Binding:
    shape_id: str
    side: str
    frac: float = 0.5
    target: str = "node"   # node | zone (a zone border: bound at any fraction)


@dataclass
class Connector:
    id: str
    points: list[Point]        # polyline; for route="curve": [start, control, end] (quadratic)
    route: str                 # straight | poly | curve
    color: str
    width: float
    dashed: bool = False
    arrow_start: bool = False
    arrow_end: bool = True
    src: Binding | None = None
    dst: Binding | None = None
    label: Shape | None = None
    dash: list[float] | None = None
    marker_start: str = "arrow"        # arrow | open-arrow | diamond | open-diamond | circle | bar | none
    marker_end: str = "arrow"
    opacity: float = 1.0
    corner_radius: float = 0.0         # route="poly": rounded bends (px, clamped to half of the shorter adjacent segment); 0 = sharp
    casing: str | None = None          # colour of a wider under-stroke on the same path (trunk cable look)
    casing_width: float = 0.0          # px of that under-stroke



def casing_under(c: "Connector") -> "Connector | None":
    """The under-stroke of a cased connector (same path, casing colour and width, no heads, label or bindings), else None."""
    if not c.casing:
        return None
    return replace(c, id=f"{c.id}-casing", color=c.casing, width=c.casing_width, dashed=False, dash=None,
                   arrow_start=False, arrow_end=False, src=None, dst=None, label=None, casing=None, casing_width=0.0)


@dataclass
class Text:
    id: str
    x: float                   # anchor x (see ``anchor``)
    y: float                   # first baseline
    block: TextBlock
    anchor: str = "start"      # start | middle | end
    letter_spacing: float = 0
    width: float | None = None
    href: str | None = None    # link target (http, https, mailto or relative); None: not a link
    href: str | None = None    # link target (http, https, mailto or relative); None: not a link

    @property
    def top(self) -> float:
        return self.y - self.block.baseline_offset()


@dataclass
class Line:
    id: str
    x1: float
    y1: float
    x2: float
    y2: float
    color: str
    width: float = 1


@dataclass
class Image:
    id: str
    path: Path
    x: float
    y: float
    w: float
    h: float


@dataclass
class Cell:
    block: TextBlock
    fill: str | None
    icon: Icon | None = None
    pad_left: float = 16
    bold: bool = False


@dataclass
class TableGrid:
    id: str
    x: float
    y: float
    col_widths: list[float]
    row_heights: list[float]
    cells: list[list[Cell]]    # row 0 is the header
    border: str
    header_radius: float = 0

    @property
    def w(self) -> float:
        return sum(self.col_widths)

    @property
    def h(self) -> float:
        return sum(self.row_heights)


Item = Shape | Connector | Text | Line | Image | TableGrid


@dataclass
class Scene:
    id: str
    title: str
    slug: str
    width: float
    height: float
    background: str
    items: list[Item] = field(default_factory=list)
    notes: str | None = None
    item_facts: dict[str, list[str]] = field(default_factory=dict)  # item id → fact ids shown on it
    sources: list[dict] = field(default_factory=list)               # review records of every fact used
    meta_tooltips: dict[str, str] = field(default_factory=dict)     # fact id → one-line provenance
    layout_overflow: tuple[int, int] | None = None  # auto layout exceeding its area (px wide, px tall)
    model_issues: list[tuple[str, str]] = field(default_factory=list)  # (item, message) from model rules
    style_warnings: list[str] = field(default_factory=list)            # stylesheet diagnostics
    annotation_issues: list[tuple[str, str, str]] = field(default_factory=list)  # (item, kind, detail)
    fits: dict[str, tuple[str, float]] = field(default_factory=dict)  # node id → (fitting strategy, final size)
    zone_headers: dict[str, tuple[float, float, float, float]] = field(default_factory=dict)  # zone id → rect
    zone_content_tops: dict[str, float] = field(default_factory=dict)  # zone model id → first y below header
    laid_out: bool = False  # positions came from a layout engine (fixed-layout checks skip it)
    flush_headers: set[str] = field(default_factory=set)  # zone ids whose corner icon sits on the outline on purpose
    check_options: dict = field(default_factory=dict)  # theme defaults.check + canvas margin, read by qa.check
    fallbacks: list[tuple[str, str, str]] = field(default_factory=list)  # (char, font role, fallback family)
    rows: list[tuple[str, list[str], bool]] = field(default_factory=list)  # (row0 | column1, node ids, same_icon_size)
    zone_children: dict[str, list[str]] = field(default_factory=dict)  # zone shape id → child shape ids (declared)
    zone_ids: dict[str, str] = field(default_factory=dict)  # zone shape id (z0) → the id the spec declares (or z0)
    diagonal_edges: list[str] = field(default_factory=list)  # edges drawn diagonally: no route set and the anchors are not aligned
    not_straight: list[str] = field(default_factory=list)  # straight=True edges that could not be made straight
    icon_sources: dict[str, tuple] = field(default_factory=dict)  # icon name → (resolved ref, source)
    vendor_hints: dict[str, tuple[str, str, str]] = field(default_factory=dict)  # node → (title, vendor ref, icon)
    glyph_mapped: dict[str, str] = field(default_factory=dict)  # char → replacement (theme text.glyph_map)
    text_sizes: dict[str, tuple[float | None, float | None]] = field(default_factory=dict)  # card → (title, body)
    contained: dict[str, str] = field(default_factory=dict)  # label id → card node id it is declared inside
    data: dict = field(default_factory=dict)  # extra data for backends (homelab: the service list of the HTML page)
    view: tuple[float, float, float, float] | None = None  # embedded in a slide: the visible box (x, y, w, h) of the canvas
    text_scale_rows: set[str] = field(default_factory=set)  # rows/columns with same_text_scale on
    version_mismatch: tuple[str, str] | None = None  # (requires, installed) when the spec's pin is not met

    def shapes(self) -> dict[str, Shape]:
        return {i.id: i for i in self.items if isinstance(i, Shape)}

    def fonts(self) -> list[FontRef]:
        """Distinct fonts used (for embedding / loading)."""
        seen: dict[tuple, FontRef] = {}

        def add(b: TextBlock):
            for f in [b.font] + [r.font for line in (b.runs or []) for r in line]:
                seen.setdefault((f.family, f.weight, f.italic), f)

        for it in self.items:
            if isinstance(it, Shape) and it.label:
                for b in it.label.blocks:
                    add(b)
            elif isinstance(it, Text):
                add(it.block)
            elif isinstance(it, Connector) and it.label and it.label.label:
                for b in it.label.label.blocks:
                    add(b)
            elif isinstance(it, TableGrid):
                for row in it.cells:
                    for c in row:
                        add(c.block)
        return list(seen.values())


def item_box(item: Item) -> tuple[float, float, float, float] | None:
    """The box (x0, y0, x1, y1) an item draws into: shapes, text, connectors (with their labels), lines, images, tables."""
    from .text import measure

    if isinstance(item, (Shape, Image, TableGrid)):
        return (item.x, item.y, item.x + item.w, item.y + item.h)
    if isinstance(item, Line):
        return (min(item.x1, item.x2), min(item.y1, item.y2), max(item.x1, item.x2), max(item.y1, item.y2))
    if isinstance(item, Text):
        b = item.block
        w = max((measure(ln, b.font) for ln in b.lines), default=0.0)
        x0 = item.x - (w if item.anchor == "end" else w / 2 if item.anchor == "middle" else 0)
        return (x0, item.top, x0 + w, item.top + b.height)
    if isinstance(item, Connector):
        xs = [p[0] for p in item.points]
        ys = [p[1] for p in item.points]
        box = (min(xs), min(ys), max(xs), max(ys))
        lb = item_box(item.label) if item.label is not None else None
        return box if lb is None else (min(box[0], lb[0]), min(box[1], lb[1]), max(box[2], lb[2]), max(box[3], lb[3]))
    return None


def embed(scene: Scene, pad: float = 8.0) -> Scene:
    """The scene as a slide element: no page chrome (bar, title, kicker, footer, logo: the slide owns them), a transparent
    canvas and a ``view`` cropped to the content, so the diagram fills the element box it is fitted to."""
    scene.items = [i for i in scene.items if not str(getattr(i, "id", "")).startswith("chrome-")]
    boxes = [b for b in (item_box(i) for i in scene.items) if b is not None]
    if boxes:
        x0, y0 = min(b[0] for b in boxes) - pad, min(b[1] for b in boxes) - pad
        x1, y1 = max(b[2] for b in boxes) + pad, max(b[3] for b in boxes) + pad
        scene.view = (x0, y0, x1 - x0, y1 - y0)
    scene.background = "none"
    return scene


def rounded_segments(points: list, radius: float) -> list[tuple]:
    """A polyline with rounded bends as drawing commands: ``("M", p)``, ``("L", p)`` and ``("Q", control, p)``. At each interior point
    the radius is clamped to half of the shorter adjacent segment; collinear and repeated points stay as plain lines."""
    pts = [p for i, p in enumerate(points) if i == 0 or (abs(p[0] - points[i - 1][0]) > 1e-9 or abs(p[1] - points[i - 1][1]) > 1e-9)]
    out: list[tuple] = [("M", pts[0])]
    for i in range(1, len(pts) - 1):
        a, b, c = pts[i - 1], pts[i], pts[i + 1]
        l1 = ((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** 0.5
        l2 = ((c[0] - b[0]) ** 2 + (c[1] - b[1]) ** 2) ** 0.5
        cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
        r = min(radius, l1 / 2, l2 / 2)
        if r < 0.5 or abs(cross) < 1e-9:
            out.append(("L", b))
            continue
        out.append(("L", (b[0] - (b[0] - a[0]) / l1 * r, b[1] - (b[1] - a[1]) / l1 * r)))
        out.append(("Q", b, (b[0] + (c[0] - b[0]) / l2 * r, b[1] + (c[1] - b[1]) / l2 * r)))
    if len(pts) > 1:
        out.append(("L", pts[-1]))
    return out
