"""Slide IR to an editable PowerPoint: native shapes, text, tables (design §4.11).

Input is the deck IR returned by :func:`spinagram.slides.build_ir` (plain dicts). Everything is a native object: boxes become
autoshapes, text blocks one text box per element with the engine's line breaks kept as explicit breaks and wrapping off, tables
native tables. CSS the exporter cannot draw natively (``css.unsupported``) fails the build unless the element is marked
``data-export="image"``. The slide XML goes through :class:`SlideXml` so animation (``p:timing``) can be appended later
without touching the shape code.
"""
from __future__ import annotations

from pathlib import Path
from typing import Any

from lxml import etree
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.enum.chart import XL_CHART_TYPE, XL_LABEL_POSITION, XL_TICK_MARK
from pptx.enum.dml import MSO_LINE
from pptx.enum.shapes import MSO_CONNECTOR
from pptx.dml.color import RGBColor
from pptx.enum.shapes import MSO_SHAPE
from pptx.enum.text import MSO_ANCHOR, PP_ALIGN
from pptx.oxml.ns import qn
from pptx.util import Emu, Pt

PX = 6350  # EMU per slide pixel: 1920 px = 13.333 in
PT_PER_PX = 0.5  # 1920 px = 960 pt


class SlideExportError(Exception):
    """The slide cannot be exported natively (unsupported CSS and similar)."""


def emu(px: float) -> Emu:
    return Emu(round(px * PX))


class SlideXml:
    """Owns the ``p:sld`` tree of one slide; the single place that would write ``p:timing`` (animation seam)."""

    def __init__(self, slide):
        self.slide = slide

    @property
    def root(self):
        return self.slide._element  # noqa: SLF001 (python-pptx exposes the tree only here)

    def append_timing(self, nodes: list[Any]) -> None:  # noqa: ARG002
        """Hook for native animation (entrance, exit, emphasis, motion path). Not exported yet: a no-op."""
        return None

    def finish(self) -> None:
        self.append_timing([])


def _rgb(c: dict) -> RGBColor:
    return RGBColor(c["r"], c["g"], c["b"])


def _set_alpha(parent, alpha: float) -> None:
    clr = parent.find(".//" + qn("a:srgbClr"))
    if clr is not None and alpha < 1.0:
        for old in clr.findall(qn("a:alpha")):
            clr.remove(old)
        a = etree.SubElement(clr, qn("a:alpha"))
        a.set("val", str(round(alpha * 100000)))


def _fill(shape, paint: dict, opacity: float) -> None:
    c = paint["color"]
    shape.fill.solid()
    shape.fill.fore_color.rgb = _rgb(c)
    _set_alpha(shape._element.spPr.find(qn("a:solidFill")), c["a"] * opacity)  # noqa: SLF001


def _shadow(shape, sh: dict) -> None:
    sp_pr = shape._element.spPr  # noqa: SLF001
    eff = etree.SubElement(sp_pr, qn("a:effectLst"))
    out = etree.SubElement(eff, qn("a:outerShdw"))
    import math
    dist = math.hypot(sh["dx"], sh["dy"]) * PX
    ang = (math.degrees(math.atan2(sh["dy"], sh["dx"])) % 360) * 60000
    out.set("blurRad", str(round(sh["blur"] * PX)))
    out.set("dist", str(round(dist)))
    out.set("dir", str(round(ang)))
    out.set("algn", "ctr")
    out.set("rotWithShape", "0")
    clr = etree.SubElement(out, qn("a:srgbClr"))
    clr.set("val", f"{sh['color']['r']:02X}{sh['color']['g']:02X}{sh['color']['b']:02X}")
    a = etree.SubElement(clr, qn("a:alpha"))
    a.set("val", str(round(sh["color"]["a"] * 100000)))


def _edges(border: dict) -> dict[str, dict | None]:
    return {side: border.get(side) for side in ("top", "right", "bottom", "left")}


def _uniform(border: dict) -> dict | None:
    e = _edges(border)
    vals = list(e.values())
    if all(v is not None for v in vals) and all(v["width"] == vals[0]["width"] and v["color"] == vals[0]["color"] for v in vals):
        return vals[0]
    return None


def _unstyle(shape) -> None:
    """Drop the theme style reference (it adds a shadow and a line); every look comes from the IR."""
    st = shape._element.find(qn("p:style"))  # noqa: SLF001
    if st is not None:
        shape._element.remove(st)  # noqa: SLF001


def _no_line(shape) -> None:
    shape.line.fill.background()


def _set_line(shape, edge: dict) -> None:
    shape.line.color.rgb = _rgb(edge["color"])
    shape.line.width = Pt(edge["width"] * PT_PER_PX)


def _box(slide, node: dict, opacity: float) -> None:
    r = node["rect"]
    radii = node["radii"]
    radius = max(radii["tl"], radii["tr"], radii["br"], radii["bl"])
    kind = MSO_SHAPE.ROUNDED_RECTANGLE if radius > 0 else MSO_SHAPE.RECTANGLE
    shape = slide.shapes.add_shape(kind, emu(r["x"]), emu(r["y"]), emu(r["w"]), emu(r["h"]))
    shape.name = node["id"]
    _unstyle(shape)
    if radius > 0:
        shape.adjustments[0] = min(0.5, radius / max(1.0, min(r["w"], r["h"])))
    solid = next((f for f in node["fills"] if f["type"] == "solid"), None)
    if solid:
        _fill(shape, solid, opacity)
    else:
        shape.fill.background()
    uni = _uniform(node["border"])
    if uni:
        _set_line(shape, uni)
        # the engine's border is inside the box; PowerPoint centres the line on the edge: inset the shape by half
        half = uni["width"] / 2
        shape.left, shape.top = emu(r["x"] + half), emu(r["y"] + half)
        shape.width, shape.height = emu(r["w"] - uni["width"]), emu(r["h"] - uni["width"])
    else:
        _no_line(shape)
    for sh in node["shadows"][:1]:
        _shadow(shape, sh)
    shape.text_frame.text = ""
    if not uni:
        for side, edge in _edges(node["border"]).items():
            if edge:
                _side_line(slide, node, side, edge)


def _side_line(slide, node: dict, side: str, edge: dict) -> None:
    r, w = node["rect"], edge["width"]
    box = {"top": (r["x"], r["y"], r["w"], w), "bottom": (r["x"], r["y"] + r["h"] - w, r["w"], w),
           "left": (r["x"], r["y"], w, r["h"]), "right": (r["x"] + r["w"] - w, r["y"], w, r["h"])}[side]
    s = slide.shapes.add_shape(MSO_SHAPE.RECTANGLE, *(emu(v) for v in box))
    s.name = f"{node['id']}#{side}"
    _unstyle(s)
    s.fill.solid()
    s.fill.fore_color.rgb = _rgb(edge["color"])
    _set_alpha(s._element.spPr.find(qn("a:solidFill")), edge["color"]["a"])  # noqa: SLF001
    _no_line(s)


def _alignment(runs: list[dict]) -> str:
    lefts = [r["rect"]["x"] for r in runs]
    rights = [r["rect"]["x"] + r["rect"]["w"] for r in runs]
    centers = [(a + b) / 2 for a, b in zip(lefts, rights)]
    if max(lefts) - min(lefts) < 1.0:
        return "left"
    if max(rights) - min(rights) < 1.0:
        return "right"
    if max(centers) - min(centers) < 1.0:
        return "center"
    return "left"


def _style_run(run, tr: dict, opacity: float) -> None:
    f = run.font
    f.name = tr["family"]
    f.size = Pt(round(tr["size"] * PT_PER_PX, 2))
    f.bold = tr["weight"] >= 600
    f.italic = bool(tr["italic"])
    f.color.rgb = _rgb(tr["color"])
    rpr = run._r.get_or_add_rPr()  # noqa: SLF001
    if tr["letter_spacing"]:
        rpr.set("spc", str(round(tr["letter_spacing"] * PT_PER_PX * 100)))
    _set_alpha(rpr, tr["color"]["a"] * opacity)


def _text(slide, node: dict, opacity: float) -> None:
    runs = node["text"]
    x0 = min(r["rect"]["x"] for r in runs)
    y0 = min(r["rect"]["y"] for r in runs)
    x1 = max(r["rect"]["x"] + r["rect"]["w"] for r in runs)
    y1 = max(r["rect"]["y"] + r["rect"]["h"] for r in runs)
    box = slide.shapes.add_textbox(emu(x0), emu(y0), emu(x1 - x0), emu(y1 - y0))
    box.name = f"{node['id']}#text"
    tf = box.text_frame
    tf.word_wrap = False
    tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
    tf.vertical_anchor = MSO_ANCHOR.TOP
    para = tf.paragraphs[0]
    para.alignment = {"left": PP_ALIGN.LEFT, "right": PP_ALIGN.RIGHT, "center": PP_ALIGN.CENTER}[_alignment(runs)]
    para.line_spacing = Pt(round(runs[0]["rect"]["h"] * PT_PER_PX, 2))  # exact: the engine's line height
    for i, tr in enumerate(runs):
        if i:
            para.add_line_break()
        _style_run(para.add_run(), tr, opacity)
        para.runs[-1].text = tr["text"]


def _table(slide, table: dict, cells: list[dict], opacity: float) -> None:
    rows = 1 + max(c["kind"]["row"] for c in cells)
    cols = 1 + max(c["kind"]["col"] for c in cells)
    r = table["rect"]
    gf = slide.shapes.add_table(rows, cols, emu(r["x"]), emu(r["y"]), emu(r["w"]), emu(r["h"]))
    gf.name = table["id"]
    tbl = gf.table
    tbl.first_row = False
    tbl.horz_banding = False
    tblpr = tbl._tbl.tblPr  # noqa: SLF001
    for attr in ("firstRow", "bandRow"):
        tblpr.set(attr, "0")
    sid = tblpr.find(qn("a:tableStyleId"))
    if sid is not None:
        tblpr.remove(sid)  # no theme style: every fill/border comes from the IR
    by_pos = {(c["kind"]["row"], c["kind"]["col"]): c for c in cells}
    for col in range(cols):
        first = by_pos.get((0, col))
        if first:
            tbl.columns[col].width = emu(first["rect"]["w"])
    for row in range(rows):
        first = next((by_pos[(row, c)] for c in range(cols) if (row, c) in by_pos), None)
        if first:
            tbl.rows[row].height = emu(first["rect"]["h"])
    for (row, col), c in by_pos.items():
        cell = tbl.cell(row, col)
        solid = next((f for f in c["fills"] if f["type"] == "solid"), None)
        if solid:
            cell.fill.solid()
            cell.fill.fore_color.rgb = _rgb(solid["color"])
        else:
            cell.fill.background()
        cr = c["rect"]
        if c["text"]:
            tr0 = c["text"][0]
            right = (tr0["rect"]["x"] - cr["x"]) > (cr["w"] - tr0["rect"]["w"]) / 2 + 1
            # the padding stays on the text side only, so the other side is slack and PowerPoint never wraps a tight cell
            pad_l = tr0["rect"]["x"] - cr["x"]
            pad_r = (cr["x"] + cr["w"]) - (tr0["rect"]["x"] + tr0["rect"]["w"])
            cell.margin_left = emu(0 if right else max(0.0, pad_l))
            cell.margin_right = emu(max(0.0, pad_r) if right else 0)
            cell.margin_top = emu(max(0.0, tr0["rect"]["y"] - cr["y"]))
            cell.margin_bottom = 0
            cell.vertical_anchor = MSO_ANCHOR.TOP
            tf = cell.text_frame
            tf.word_wrap = False
            para = tf.paragraphs[0]
            para.alignment = PP_ALIGN.RIGHT if right else PP_ALIGN.LEFT
            para.line_spacing = Pt(round(tr0["rect"]["h"] * PT_PER_PX, 2))
            for i, tr in enumerate(c["text"]):
                if i:
                    para.add_line_break()
                _style_run(para.add_run(), tr, opacity)
                para.runs[-1].text = tr["text"]
        _cell_borders(cell, c["border"])


def _cell_borders(cell, border: dict) -> None:
    tcpr = cell._tc.get_or_add_tcPr()  # noqa: SLF001
    for side, tag in (("left", "a:lnL"), ("right", "a:lnR"), ("top", "a:lnT"), ("bottom", "a:lnB")):
        ln = tcpr.find(qn(tag))
        if ln is not None:
            tcpr.remove(ln)
        edge = border.get(side)
        ln = etree.Element(qn(tag))
        if edge:
            ln.set("w", str(round(edge["width"] * PT_PER_PX * 12700)))
            fill = etree.SubElement(ln, qn("a:solidFill"))
            clr = etree.SubElement(fill, qn("a:srgbClr"))
            clr.set("val", f"{edge['color']['r']:02X}{edge['color']['g']:02X}{edge['color']['b']:02X}")
        else:
            ln.set("w", "0")
            etree.SubElement(ln, qn("a:noFill"))
        # borders must precede the cell fill in a:tcPr
        tcpr.insert(0, ln)


def _hex(color: str) -> RGBColor:
    return RGBColor.from_string(color.lstrip("#").upper())


def _chart(slide, node: dict) -> None:
    """A native, data-editable column chart; its plot area is pinned to the IR layout so the annotation shapes line up."""
    spec, lay = node["data"]["spec"], node["data"]["layout"]
    series = spec["series"][0]
    data = CategoryChartData()
    data.categories = spec["categories"]
    data.add_series(series["name"], series["values"])
    f = lay["frame"]
    gf = slide.shapes.add_chart(XL_CHART_TYPE.COLUMN_CLUSTERED, emu(f["x"]), emu(f["y"]), emu(f["w"]), emu(f["h"]), data)
    gf.name = node["id"]
    chart = gf.chart
    chart.has_legend = False
    chart.has_title = False
    chart.font.name = lay["font_family"]
    colors = lay["colors"]
    plot = chart.plots[0]
    plot.gap_width = round(lay["gap"] * 100)
    plot.vary_by_categories = False
    ser = plot.series[0]
    ser.format.fill.solid()
    ser.format.fill.fore_color.rgb = _hex(colors["accent"])
    for bar in lay["bars"]:
        if bar["highlighted"]:
            pt = ser.points[bar["index"]]
            pt.format.fill.solid()
            pt.format.fill.fore_color.rgb = _hex(colors["highlight"])
    if spec.get("valueLabels", True):
        plot.has_data_labels = True
        dl = plot.data_labels
        dl.position = XL_LABEL_POSITION.OUTSIDE_END
        dl.font.size = Pt(lay["label_size"] * PT_PER_PX)
        dl.font.bold = True
        dl.font.color.rgb = RGBColor(0x1F, 0x29, 0x33)
        dl.number_format = "General"
        dl.number_format_is_linked = False
        for bar in lay["bars"]:
            if bar.get("label_inside"):  # above the bar the label would touch the reference line
                pdl = ser.points[bar["index"]].data_label
                pdl.position = XL_LABEL_POSITION.INSIDE_END
                pdl.font.size = Pt(lay["label_size"] * PT_PER_PX)
                pdl.font.bold = True
                pdl.font.color.rgb = RGBColor(0xFF, 0xFF, 0xFF)
    va, ca = chart.value_axis, chart.category_axis
    va.minimum_scale, va.maximum_scale, va.major_unit = 0, lay["y_max"], lay["y_step"]
    va.has_major_gridlines = True
    va.major_gridlines.format.line.color.rgb = _hex(colors["grid"])
    va.major_gridlines.format.line.width = Pt(0.5)
    va.format.line.fill.background()
    va.major_tick_mark = XL_TICK_MARK.NONE
    for axis in (va, ca):
        axis.tick_labels.font.size = Pt(lay["axis_size"] * PT_PER_PX)
        axis.tick_labels.font.color.rgb = _hex(colors["text"])
    ca.format.line.color.rgb = _hex(colors["text"])
    ca.format.line.width = Pt(1)
    ca.major_tick_mark = XL_TICK_MARK.NONE
    plot_area = chart._chartSpace.chart.plotArea  # noqa: SLF001
    for old in plot_area.findall(qn("c:layout")):
        plot_area.remove(old)
    p = lay["plot"]
    layout = etree.Element(qn("c:layout"))
    ml = etree.SubElement(layout, qn("c:manualLayout"))
    for tag, val in (("layoutTarget", "inner"), ("xMode", "edge"), ("yMode", "edge"),
                     ("x", (p["x"] - f["x"]) / f["w"]), ("y", (p["y"] - f["y"]) / f["h"]),
                     ("w", p["w"] / f["w"]), ("h", p["h"] / f["h"])):
        etree.SubElement(ml, qn(f"c:{tag}")).set("val", val if isinstance(val, str) else f"{val:.6f}")
    plot_area.insert(0, layout)
    ref = lay.get("reference")
    if ref:
        line = slide.shapes.add_connector(MSO_CONNECTOR.STRAIGHT, emu(ref["x0"]), emu(ref["y"]), emu(ref["x1"]), emu(ref["y"]))
        line.name = f"{node['id']}#reference"
        _unstyle(line)
        line.line.color.rgb = _hex(colors["reference"])
        line.line.width = Pt(3 * PT_PER_PX)
        line.line.dash_style = MSO_LINE.DASH
        box = slide.shapes.add_textbox(emu(ref["x1"] - 300), emu(ref["y"] - 12 - lay["axis_size"] * 1.4), emu(300), emu(lay["axis_size"] * 1.4))
        box.name = f"{node['id']}#reference-label"
        tf = box.text_frame
        tf.word_wrap = True  # a fixed-width box: right alignment is relative to it (wrap=none boxes anchor left)
        tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
        para = tf.paragraphs[0]
        para.alignment = PP_ALIGN.RIGHT
        run = para.add_run()
        run.text = ref["label"]
        run.font.name = lay["font_family"]
        run.font.size = Pt(lay["axis_size"] * PT_PER_PX)
        run.font.bold = True
        run.font.color.rgb = _hex(colors["reference"])


def _opacity(by_id: dict[str, dict], node: dict) -> float:
    o, cur = node["opacity"], node
    while cur["parent"] is not None and cur["parent"] in by_id:
        cur = by_id[cur["parent"]]
        o *= cur["opacity"]
    return o


def _check_unsupported(slide: dict) -> None:
    by_id = {n["id"]: n for n in slide["nodes"]}
    bad = []
    for u in slide["css"]["unsupported"]:
        n = by_id.get(u["element"])
        if n is not None and n["export"] == "image":
            continue
        bad.append(f"{u['element']}: {u['property']}")
    if bad:
        raise SlideExportError(
            f"slide `{slide['id']}` uses CSS that cannot be exported as native PowerPoint objects (mark the element "
            f"data-export=\"image\" to export it as a picture): " + "; ".join(bad))


def _notes(slide, ir_slide: dict) -> None:
    lines = [ir_slide["notes"]] if ir_slide["notes"] else []
    if ir_slide["provenance"]:
        lines.append("")
        lines.append("Data used on this slide:")
        for p in ir_slide["provenance"]:
            flag = " [EXAMPLE]" if p["example"] else ""
            lines.append(f"- {p['kind']} `{p['id']}` from `{p['source']}`: {p['value']}{flag}")
    slide.notes_slide.notes_text_frame.text = "\n".join(lines)


def export_pptx(ir: dict[str, Any], path: str | Path) -> Path:
    """Write ``ir`` (a deck IR) as a .pptx; raises :class:`SlideExportError` on CSS that is not exportable."""
    prs = Presentation()
    prs.slide_width, prs.slide_height = emu(1920), emu(1080)
    blank = prs.slide_layouts[6]
    for s in ir["slides"]:
        _check_unsupported(s)
        slide = prs.slides.add_slide(blank)
        xml = SlideXml(slide)
        by_id = {n["id"]: n for n in s["nodes"]}
        tables = {n["id"] for n in s["nodes"] if n["kind"]["type"] == "table"}

        def in_table(node: dict) -> bool:
            cur = node
            while cur["parent"] is not None and cur["parent"] in by_id:
                cur = by_id[cur["parent"]]
                if cur["id"] in tables:
                    return True
            return False

        done: set[str] = set()
        for n in s["nodes"]:
            if n["id"] in done:
                continue
            op = _opacity(by_id, n)
            if op <= 0:
                continue
            if n["kind"]["type"] == "chart" and n.get("data") and "layout" in n["data"]:
                _chart(slide, n)
                continue
            if n["kind"]["type"] == "table":
                cells = [c for c in s["nodes"] if c["kind"]["type"] == "cell" and in_table(c) and _table_of(by_id, c) == n["id"]]
                if cells:
                    _table(slide, n, cells, op)
                done.add(n["id"])
                done.update(c["id"] for c in s["nodes"] if in_table(c) and _table_of(by_id, c) == n["id"])
                continue
            if n["fills"] or n["shadows"] or any(n["border"].get(side) for side in ("top", "right", "bottom", "left")):
                _box(slide, n, op)
            if n["text"]:
                _text(slide, n, op)
        _notes(slide, s)
        xml.finish()
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    prs.save(out)
    return out


def _table_of(by_id: dict[str, dict], node: dict) -> str | None:
    cur = node
    while cur["parent"] is not None and cur["parent"] in by_id:
        cur = by_id[cur["parent"]]
        if cur["kind"]["type"] == "table":
            return cur["id"]
    return None
