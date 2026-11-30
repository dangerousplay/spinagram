"""Slide IR to an editable PowerPoint: native shapes, text, tables (design §4.11).

Input is the deck IR returned by :func:`spinagram.slides.build_ir` (plain dicts). Everything is a native object: boxes become
autoshapes, text blocks one text box per element with the engine's line breaks kept as explicit breaks and wrapping off, tables
native tables. CSS the exporter cannot draw natively (``css.unsupported``) fails the build unless the element is marked
``data-export="image"``. The slide XML goes through :class:`SlideXml` so animation (``p:timing``) can be appended later
without touching the shape code.
"""
from __future__ import annotations

import re
from pathlib import Path
from typing import Any

from lxml import etree
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.enum.chart import XL_CHART_TYPE, XL_LABEL_POSITION, XL_LEGEND_POSITION, XL_TICK_MARK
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
    """An outer shadow; the spread (CSS fourth length) becomes the shadow's scale (`sx`/`sy`: the box grown by the spread on every side)."""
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
    spread = sh.get("spread", 0.0)
    if spread > 0 and shape.width and shape.height:
        out.set("sx", str(round((shape.width + 2 * spread * PX) / shape.width * 100000)))
        out.set("sy", str(round((shape.height + 2 * spread * PX) / shape.height * 100000)))
    clr = etree.SubElement(out, qn("a:srgbClr"))
    clr.set("val", f"{sh['color']['r']:02X}{sh['color']['g']:02X}{sh['color']['b']:02X}")
    a = etree.SubElement(clr, qn("a:alpha"))
    a.set("val", str(round(sh["color"]["a"] * 100000)))


def _edges(border: dict) -> dict[str, dict | None]:
    return {side: border.get(side) for side in ("top", "right", "bottom", "left")}


def _uniform(border: dict) -> dict | None:
    e = _edges(border)
    vals = list(e.values())
    if all(v is not None for v in vals) and all(v["width"] == vals[0]["width"] and v["color"] == vals[0]["color"] and v.get("style") == vals[0].get("style") for v in vals):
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
    dash = {"dashed": MSO_LINE.DASH, "dotted": MSO_LINE.ROUND_DOT}.get(edge.get("style", "solid"))
    if dash is not None:  # native prstDash
        shape.line.dash_style = dash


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


_BULLETS = {"•", "◦", "▪", "‣", "-", "–", "∙"}


def _split_marker(node: dict) -> tuple[dict | None, list[dict]]:
    """A list item's marker run (the engine paints the bullet as a text run left of the text) and the remaining runs."""
    runs = node["text"]
    if node["tag"] != "li" or len(runs) < 2:
        return None, runs
    for r in runs:
        t = r["text"].strip()
        if t in _BULLETS or re.fullmatch(r"\d+[.)]", t):
            return r, [x for x in runs if x is not r]
    return None, runs


def _bullet(para, marker: dict, text_x: float, box_x: float) -> None:
    """Native paragraph bullet in the marker's colour; hanging indent from the marker to the text."""
    ppr = para._p.get_or_add_pPr()  # noqa: SLF001
    hang = round((text_x - box_x) * PX)
    ppr.set("marL", str(hang))
    ppr.set("indent", str(-hang))
    for tag in ("a:buClr", "a:buNone", "a:buChar", "a:buAutoNum"):
        for old in ppr.findall(qn(tag)):
            ppr.remove(old)
    c = marker["color"]
    clr = etree.SubElement(etree.SubElement(ppr, qn("a:buClr")), qn("a:srgbClr"))
    clr.set("val", f"{c['r']:02X}{c['g']:02X}{c['b']:02X}")
    t = marker["text"].strip()
    if re.fullmatch(r"\d+[.)]", t):
        etree.SubElement(ppr, qn("a:buAutoNum")).set("type", "arabicPeriod" if t.endswith(".") else "arabicParenR")
    else:
        etree.SubElement(ppr, qn("a:buChar")).set("char", "•" if t == "•" else t)


def _pitch(runs: list[dict]) -> float:
    """The distance between the lines of a paragraph: the CSS line-height (the run rect is only the font's own line box)."""
    if len(runs) > 1:
        return max(1.0, runs[1]["rect"]["y"] - runs[0]["rect"]["y"])
    return runs[0]["rect"]["h"]


def _text(slide, node: dict, opacity: float) -> None:
    marker, runs = _split_marker(node)
    x0 = min(r["rect"]["x"] for r in runs)
    text_x = x0
    if marker:
        x0 = min(x0, marker["rect"]["x"])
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
    if marker:
        _bullet(para, marker, text_x, x0)
    para.line_spacing = Pt(round(_pitch(runs) * PT_PER_PX, 2))  # exact: the engine's line pitch (CSS line-height), not the glyph box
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
            pad_l = tr0["rect"]["x"] - cr["x"]
            pad_r = (cr["x"] + cr["w"]) - (tr0["rect"]["x"] + tr0["rect"]["w"])
            # V-18: left, right or centred as the engine placed the text (a `th` is centred by the user agent unless text-align says otherwise)
            right = pad_l > pad_r + 2
            centred = not right and abs(pad_l - pad_r) <= 2 and pad_l > 8
            # the padding stays on the text side only, so the other side is slack and PowerPoint never wraps a tight cell
            cell.margin_left = emu(0 if right or centred else max(0.0, pad_l))
            cell.margin_right = emu(max(0.0, pad_r) if right else 0)
            if centred:
                cell.margin_left = cell.margin_right = 0
            cell.margin_top = emu(max(0.0, tr0["rect"]["y"] - cr["y"]))
            cell.margin_bottom = 0
            cell.vertical_anchor = MSO_ANCHOR.TOP
            tf = cell.text_frame
            tf.word_wrap = False
            para = tf.paragraphs[0]
            para.alignment = PP_ALIGN.RIGHT if right else PP_ALIGN.CENTER if centred else PP_ALIGN.LEFT
            para.line_spacing = Pt(round(_pitch(c["text"]) * PT_PER_PX, 2))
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


def _textbox(slide, name: str, x: float, y: float, w: float, h: float, text: str, *, size: float, color: str,
             bold: bool = False, align=PP_ALIGN.LEFT, family: str = "Noto Sans") -> None:
    box = slide.shapes.add_textbox(emu(x), emu(y), emu(w), emu(h))
    box.name = name
    tf = box.text_frame
    tf.word_wrap = True  # fixed-width box: alignment is relative to it
    tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
    tf.vertical_anchor = MSO_ANCHOR.MIDDLE
    para = tf.paragraphs[0]
    para.alignment = align
    run = para.add_run()
    run.text = text
    run.font.name, run.font.size, run.font.bold = family, Pt(size * PT_PER_PX), bold
    run.font.color.rgb = _hex(color)


def _rect_shape(slide, name: str, r: dict, color: str, alpha: float = 1.0, radius: float = 0.0) -> None:
    kind = MSO_SHAPE.ROUNDED_RECTANGLE if radius else MSO_SHAPE.RECTANGLE
    shp = slide.shapes.add_shape(kind, emu(r["x"]), emu(r["y"]), emu(r["w"]), emu(r["h"]))
    shp.name = name
    _unstyle(shp)
    shp.fill.solid()
    shp.fill.fore_color.rgb = _hex(color)
    if alpha < 1.0:
        _set_alpha(shp._element.spPr.find(qn("a:solidFill")), alpha)  # noqa: SLF001
    if radius:
        shp.adjustments[0] = min(0.5, radius / max(1.0, min(r["w"], r["h"])))
    _no_line(shp)


def _line_shape(slide, name: str, x0: float, y0: float, x1: float, y1: float, color: str, width_px: float, dash=None) -> None:
    ln = slide.shapes.add_connector(MSO_CONNECTOR.STRAIGHT, emu(x0), emu(y0), emu(x1), emu(y1))
    ln.name = name
    _unstyle(ln)
    ln.line.color.rgb = _hex(color)
    ln.line.width = Pt(width_px * PT_PER_PX)
    if dash:
        ln.line.dash_style = dash


def _pin_plot(chart, lay: dict, box: dict) -> None:
    """Fix the inner plot area to ``box`` (slide px) so PowerPoint cannot re-flow it and annotation shapes line up."""
    f = lay["frame"]
    plot_area = chart._chartSpace.chart.plotArea  # noqa: SLF001
    for old in plot_area.findall(qn("c:layout")):
        plot_area.remove(old)
    layout = etree.Element(qn("c:layout"))
    ml = etree.SubElement(layout, qn("c:manualLayout"))
    for tag, val in (("layoutTarget", "inner"), ("xMode", "edge"), ("yMode", "edge"),
                     ("x", (box["x"] - f["x"]) / f["w"]), ("y", (box["y"] - f["y"]) / f["h"]),
                     ("w", box["w"] / f["w"]), ("h", box["h"] / f["h"])):
        etree.SubElement(ml, qn(f"c:{tag}")).set("val", val if isinstance(val, str) else f"{val:.6f}")
    plot_area.insert(0, layout)


def _pin_legend(chart, lay: dict) -> None:
    """Left-align the legend over the plot like the preview: a manual layout from the legend items' own positions."""
    items = lay["legend"]
    if not items:
        return
    f = lay["frame"]
    x0 = items[0]["x"]
    last = items[-1]
    x1 = last["x"] + 36 + len(last["name"]) * lay["axis_size"] * 0.6
    legend = chart._chartSpace.chart.find(qn("c:legend"))  # noqa: SLF001
    for old in legend.findall(qn("c:layout")):
        legend.remove(old)
    layout = etree.Element(qn("c:layout"))
    ml = etree.SubElement(layout, qn("c:manualLayout"))
    for tag, val in (("xMode", "edge"), ("yMode", "edge"), ("x", (x0 - f["x"]) / f["w"]), ("y", (items[0]["y"] - f["y"] - 4) / f["h"]),
                     ("w", (x1 - x0) / f["w"]), ("h", 34 / f["h"])):
        etree.SubElement(ml, qn(f"c:{tag}")).set("val", val if isinstance(val, str) else f"{val:.6f}")
    legend.find(qn("c:legendPos")).addnext(layout)


def _style_axes(chart, lay: dict, horizontal: bool) -> None:
    colors = lay["colors"]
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
    skip = lay.get("label_skip", 1)
    if skip > 1 and not horizontal:  # the same thinning rule as the preview
        cat_ax = ca._element  # noqa: SLF001
        for tag in ("c:tickLblSkip", "c:tickMarkSkip"):
            for old in cat_ax.findall(qn(tag)):
                cat_ax.remove(old)
        el = etree.SubElement(cat_ax, qn("c:tickLblSkip"))
        el.set("val", str(skip))
        nm = cat_ax.find(qn("c:noMultiLvlLbl"))
        if nm is not None:
            cat_ax.remove(el)
            nm.addprevious(el)


def _data_labels(plot, lay: dict) -> None:
    plot.has_data_labels = True
    dl = plot.data_labels
    dl.position = XL_LABEL_POSITION.OUTSIDE_END
    dl.font.size = Pt(lay["label_size"] * PT_PER_PX)
    dl.font.bold = True
    dl.font.color.rgb = RGBColor(0x1F, 0x29, 0x33)
    dl.number_format = "General"
    dl.number_format_is_linked = False


def _annotations(slide, node: dict, lay: dict) -> None:
    """Bands, events, reference line, end labels: native shapes positioned from the layout numbers."""
    colors, nid, fam = lay["colors"], node["id"], lay["font_family"]
    for i, b in enumerate(lay["bands"]):
        _rect_shape(slide, f"{nid}#band{i}", b["rect"], colors["positive"], 0.18)
        _textbox(slide, f"{nid}#band{i}-label", b["rect"]["x"] + 12, b["rect"]["y"] + 4, 400, lay["axis_size"] * 1.4, b["label"],
                 size=lay["axis_size"], color=colors["positive"], bold=True, family=fam)
    for i, e in enumerate(lay["events"]):
        _line_shape(slide, f"{nid}#event{i}", e["x"], e["y0"], e["x"], e["y1"], colors["text"], 2, MSO_LINE.ROUND_DOT)
        _textbox(slide, f"{nid}#event{i}-label", e["x"] + 8, e["y0"], 300, lay["axis_size"] * 1.4, e["label"], size=lay["axis_size"], color=colors["text"], bold=True, family=fam)
    ref = lay.get("reference")
    if ref:
        if lay["horizontal"]:
            _line_shape(slide, f"{nid}#reference", ref["pos"], ref["from"], ref["pos"], ref["to"], colors["reference"], 3, MSO_LINE.DASH)
            _textbox(slide, f"{nid}#reference-label", ref["pos"] - 150, ref["from"] - 8 - lay["axis_size"] * 1.4, 300, lay["axis_size"] * 1.4, ref["label"],
                     size=lay["axis_size"], color=colors["reference"], bold=True, align=PP_ALIGN.CENTER, family=fam)
        else:
            _line_shape(slide, f"{nid}#reference", ref["from"], ref["pos"], ref["to"], ref["pos"], colors["reference"], 3, MSO_LINE.DASH)
            at_start = ref.get("label_at_start", False)
            _textbox(slide, f"{nid}#reference-label", ref["from"] if at_start else ref["to"] - 300, ref["pos"] - 12 - lay["axis_size"] * 1.4, 300, lay["axis_size"] * 1.4, ref["label"],
                     size=lay["axis_size"], color=colors["reference"], bold=True, align=PP_ALIGN.LEFT if at_start else PP_ALIGN.RIGHT, family=fam)
    for i, e in enumerate(lay["end_labels"]):
        _textbox(slide, f"{nid}#end{i}", e["x"], e["y"] - lay["axis_size"], 220, lay["axis_size"] * 1.4, e["text"], size=lay["axis_size"], color=e["color"], bold=True, family=fam)


def _chart(slide, node: dict) -> None:
    """A native, data-editable chart (or native shapes for a heatmap); the plot area is pinned to the IR layout."""
    spec, lay = node["data"]["spec"], node["data"]["layout"]
    kind, f = lay["kind"], lay["frame"]
    if kind == "heatmap":
        _heatmap(slide, node, lay)
        return
    data = CategoryChartData()
    flip = lay["horizontal"]  # PowerPoint draws the first category of a bar chart at the bottom: feed them in reverse
    cats = [c["text"] for c in lay["categories"]]
    data.categories = (cats[::-1] if flip else cats) if kind not in ("doughnut", "ring") else [a["name"] for a in lay["arcs"]]
    n_cat = len(cats)

    def order(values):
        return list(values)[::-1] if flip else list(values)

    series = lay["series"]
    if kind in ("doughnut", "ring"):
        data.add_series(spec["series"][0]["name"], [a["value"] for a in lay["arcs"]])
        ctype = XL_CHART_TYPE.DOUGHNUT
    elif kind == "waterfall":
        steps = _waterfall_series(spec)
        data.add_series("base", steps[0])
        data.add_series(spec["series"][0]["name"], steps[1])
        ctype = XL_CHART_TYPE.COLUMN_STACKED
    elif kind == "bullet":
        rng = sorted(spec["ranges"], reverse=True)
        for r in rng:
            data.add_series(f"range {r:g}", [r] * n_cat)
        ctype = XL_CHART_TYPE.BAR_CLUSTERED
    else:
        for s in spec["series"]:
            data.add_series(s["name"], order(s["values"]))
        ctype = {"column": XL_CHART_TYPE.COLUMN_CLUSTERED, "bar": XL_CHART_TYPE.BAR_CLUSTERED, "stacked": XL_CHART_TYPE.COLUMN_STACKED,
                 "line": XL_CHART_TYPE.LINE_MARKERS, "area": XL_CHART_TYPE.AREA}[kind]
    gf = slide.shapes.add_chart(ctype, emu(f["x"]), emu(f["y"]), emu(f["w"]), emu(f["h"]), data)
    gf.name = node["id"]
    chart = gf.chart
    chart.has_title = False
    chart.font.name = lay["font_family"]
    colors = lay["colors"]
    plot = chart.plots[0]
    if kind in ("doughnut", "ring"):
        _doughnut(slide, node, chart, lay)
        return
    chart.has_legend = bool(lay["legend"])
    if chart.has_legend:
        chart.legend.include_in_layout = False
        chart.legend.position = XL_LEGEND_POSITION.TOP
        chart.legend.font.size = Pt(lay["axis_size"] * PT_PER_PX)
        chart.legend.font.color.rgb = _hex(colors["text"])
        _pin_legend(chart, lay)
    horizontal = lay["horizontal"]
    if kind in ("column", "bar", "stacked", "waterfall", "bullet"):
        plot.gap_width = round(lay["gap"] * 100) if kind != "bullet" else 43
        plot.vary_by_categories = False
    if kind in ("stacked", "waterfall"):
        plot.overlap = 100
    if kind == "bullet":
        plot.overlap = 100
    if kind == "waterfall":
        base_ser, ser = plot.series[0], plot.series[1]
        base_ser.format.fill.background()
        base_ser.format.line.fill.background()
        ser.format.fill.solid()
        ser.format.fill.fore_color.rgb = _hex(series[0]["color"])
        for b in series[0]["bars"]:
            pt = ser.points[b["index"]]
            pt.format.fill.solid()
            pt.format.fill.fore_color.rgb = _hex(b["color"])
    elif kind == "bullet":
        shades, nr = ["#c9d0d8", "#dde2e8", "#eef1f4"], len(spec["ranges"])
        for i, ser in enumerate(plot.series):
            ser.format.fill.solid()
            ser.format.fill.fore_color.rgb = _hex(shades[min(nr - 1 - i, 2)])  # widest range first, lightest shade
    else:
        for i, ser in enumerate(plot.series):
            color = series[i]["color"]
            if kind in ("line",):
                ser.format.line.color.rgb = _hex(color)
                ser.format.line.width = Pt(4 * PT_PER_PX)
                ser.smooth = False
                ser.marker.format.fill.solid()
                ser.marker.format.fill.fore_color.rgb = _hex(color)
                ser.marker.format.line.color.rgb = _hex(color)
                for p in series[i]["points"]:
                    if p["forecast"] and p["x"] != series[i]["points"][0]["x"]:
                        idx = series[i]["points"].index(p)
                        ser.points[idx].format.line.dash_style = MSO_LINE.DASH
                        ser.points[idx].format.line.color.rgb = _hex(color)
            else:
                ser.format.fill.solid()
                ser.format.fill.fore_color.rgb = _hex(color)
                if kind == "area":
                    _set_alpha(ser._element.spPr.find(qn("a:solidFill")), 0.45)  # noqa: SLF001
            if kind in ("column", "bar") and len(plot.series) == 1:
                for bar in series[0]["bars"]:
                    if bar["highlighted"]:
                        pt = ser.points[n_cat - 1 - bar["index"] if flip else bar["index"]]
                        pt.format.fill.solid()
                        pt.format.fill.fore_color.rgb = _hex(colors["highlight"])
    if kind in ("column", "bar") and len(plot.series) == 1 and spec.get("valueLabels", True):
        _data_labels(plot, lay)
        for bar in series[0]["bars"]:
            if bar["label_inside"]:  # above the bar the label would touch the reference line
                pdl = plot.series[0].points[n_cat - 1 - bar["index"] if flip else bar["index"]].data_label
                pdl.position = XL_LABEL_POSITION.INSIDE_END
                pdl.font.size = Pt(lay["label_size"] * PT_PER_PX)
                pdl.font.bold = True
                pdl.font.color.rgb = RGBColor(0xFF, 0xFF, 0xFF)
    _style_axes(chart, lay, horizontal)
    _pin_plot(chart, lay, lay["plot"])
    if kind == "waterfall" and spec.get("valueLabels", True):
        # stacked charts allow no outside-end data labels: aligned native text above each step, as in the preview
        for b in series[0]["bars"]:
            r = b["rect"]
            _textbox(slide, f"{node['id']}#label{b['index']}", r["x"] - 20, b["label_y"] - lay["label_size"] * 1.1, r["w"] + 40, lay["label_size"] * 1.4,
                     b["label"], size=lay["label_size"], color="#1F2933", bold=True, align=PP_ALIGN.CENTER, family=lay["font_family"])
    if kind == "bullet":
        # one bar group has one thickness, so the thin measure is a native shape aligned to the plot, over the range bands
        for b in series[1]["bars"]:
            _rect_shape(slide, f"{node['id']}#measure{b['index']}", b["rect"], b["color"])
    _annotations(slide, node, lay)
    if lay.get("target"):
        x, y0, y1 = lay["target"]
        _line_shape(slide, f"{node['id']}#target", x, y0 + 6, x, y1 - 6, "#1F2933", 6)


def _waterfall_series(spec: dict) -> tuple[list[float], list[float]]:
    run, base, height = 0.0, [], []
    for i, v in enumerate(spec["series"][0]["values"]):
        if i in spec.get("totals", []):
            base.append(0.0)
            height.append(v)
            run = v
        else:
            nxt = run + v
            base.append(min(run, nxt))
            height.append(abs(v))
            run = nxt
    return base, height


def _doughnut(slide, node: dict, chart, lay: dict) -> None:
    plot = chart.plots[0]
    chart.has_legend = bool(lay["legend"])
    if chart.has_legend:
        chart.legend.include_in_layout = False
        chart.legend.position = XL_LEGEND_POSITION.TOP
        chart.legend.font.size = Pt(lay["axis_size"] * PT_PER_PX)
        _pin_legend(chart, lay)
    plot.vary_by_categories = True
    ser = plot.series[0]
    for i, arc in enumerate(lay["arcs"]):
        pt = ser.points[i]
        pt.format.fill.solid()
        pt.format.fill.fore_color.rgb = _hex(arc["color"])
        pt.format.line.color.rgb = RGBColor(0xFF, 0xFF, 0xFF)
    hole = chart._chartSpace.xpath(".//c:doughnutChart/c:holeSize")  # noqa: SLF001
    if hole:
        hole[0].set("val", str(round(lay["hole"] * 100)))
    if lay["kind"] == "doughnut":
        plot.has_data_labels = True
        dl = plot.data_labels
        dl.font.size = Pt(lay["label_size"] * PT_PER_PX)
        dl.font.bold = True
        dl.font.color.rgb = RGBColor(0xFF, 0xFF, 0xFF)
        dl.number_format, dl.number_format_is_linked = "General", False
        dl.show_value, dl.show_category_name, dl.show_percentage = True, False, False  # python-pptx writes none of them by default
    cx, cy, r = lay["circle"]
    _pin_plot(chart, lay, {"x": cx - r, "y": cy - r, "w": 2 * r, "h": 2 * r})
    if lay.get("center"):
        text, x, y = lay["center"]
        size = lay["label_size"] * 2.2
        _textbox(slide, f"{node['id']}#center", x - r * lay["hole"], y - size, 2 * r * lay["hole"], size * 2, text,
                 size=size, color="#1F2933", bold=True, align=PP_ALIGN.CENTER, family=lay["font_family"])


def _heatmap(slide, node: dict, lay: dict) -> None:
    """No native chart type: native rectangles with a value label each, plus row and column labels."""
    nid, fam, colors = node["id"], lay["font_family"], lay["colors"]
    for c in lay["categories"]:
        _textbox(slide, f"{nid}#col{c['index']}", c["x"] - 100, c["y"] - lay["axis_size"], 200, lay["axis_size"] * 1.4, c["text"],
                 size=lay["axis_size"], color=colors["text"], align=PP_ALIGN.CENTER, family=fam)
    ncols = max(1, len(lay["categories"]))
    for i, cell in enumerate(lay["cells"]):
        r = cell["rect"]
        _rect_shape(slide, f"{nid}#cell{i}", r, cell["color"], radius=6)
        _textbox(slide, f"{nid}#cell{i}-label", r["x"], r["y"], r["w"], r["h"], cell["label"], size=lay["label_size"], color=cell["text_color"],
                 bold=True, align=PP_ALIGN.CENTER, family=fam)
        if i % ncols == 0:
            row = lay["series"][i // ncols]["name"]
            _textbox(slide, f"{nid}#row{i // ncols}", lay["plot"]["x"] - 176, r["y"], 160, r["h"], row, size=lay["axis_size"], color=colors["text"],
                     align=PP_ALIGN.RIGHT, family=fam)


def _diagram(slide, node: dict, scene, svg_parts: dict) -> None:
    """The diagram's own native shapes and bound connectors, grouped and scaled to fit the node box (aspect kept, centred)."""
    from .pptx import _e, _Slide
    before = len(slide.shapes)
    _Slide(None, scene, "vector", svg_parts, slide=slide).build()
    new = list(slide.shapes)[before:]
    if not new:
        return
    grp = slide.shapes.add_group_shape(new)
    grp.name = node["id"]
    r = node["rect"]
    vx, vy, vw, vh = scene.view or (0.0, 0.0, scene.width, scene.height)
    k = min(r["w"] / vw, r["h"] / vh)  # the same aspect-fit as the SVG writer's nested viewBox (meet, centred)
    w, h = vw * k, vh * k
    xfrm = grp._element.grpSpPr.find(qn("a:xfrm"))  # noqa: SLF001
    for tag, (a, b) in (("a:chOff", (_e(vx), _e(vy))), ("a:chExt", (_e(vw), _e(vh)))):
        el = xfrm.find(qn(tag))
        el.set("x" if tag == "a:chOff" else "cx", str(a))
        el.set("y" if tag == "a:chOff" else "cy", str(b))
    grp.left, grp.top = emu(r["x"] + (r["w"] - w) / 2), emu(r["y"] + (r["h"] - h) / 2)
    grp.width, grp.height = emu(w), emu(h)


def _icon(slide, node: dict, path: Path, svg_parts: dict) -> None:
    """A picture: SVG with a PNG fallback (the shared diagram code path), or a raster file as is."""
    from .pptx import _Slide
    helper = object.__new__(_Slide)
    helper.slide, helper.svg, helper.svg_parts = slide, "vector", svg_parts
    r = node["rect"]
    helper.picture(slide.shapes, path, r["x"], r["y"], r["w"], r["h"], node["id"])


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
    svg_parts: dict = {}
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
            if n["kind"]["type"] == "icon" and n["id"] in ir.get("_icons", {}):
                _icon(slide, n, ir["_icons"][n["id"]], svg_parts)
                continue
            if n["kind"]["type"] == "diagram" and n["id"] in ir.get("_scenes", {}):
                _diagram(slide, n, ir["_scenes"][n["id"]], svg_parts)
                continue
            if n["kind"]["type"] == "chart" and n.get("data") and "layout" in n["data"]:
                _chart(slide, n)
                continue
            if n["kind"]["type"] == "table":
                cells = [c for c in s["nodes"] if c["kind"]["type"] == "cell" and in_table(c) and _table_of(by_id, c) == n["id"]]
                if cells:
                    _table(slide, n, cells, op)
                done.add(n["id"])
                inside = [c for c in s["nodes"] if in_table(c) and _table_of(by_id, c) == n["id"]]
                # a cell's own text lives in the native table; a badge or any other painted element inside a cell is drawn as native
                # shapes over it (with the elements nested in it), so rich cells keep their content
                done.update(c["id"] for c in inside if not _rich_in_cell(by_id, c, n["id"]))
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


def _painted(node: dict) -> bool:
    return bool(node["fills"] or node["shadows"] or any(node["border"].get(side) for side in ("top", "right", "bottom", "left")))


def _rich_in_cell(by_id: dict[str, dict], node: dict, table_id: str) -> bool:
    """Whether ``node`` is, or sits in, a painted or text-bearing non-cell element inside a cell of ``table_id`` (a badge, a chip, a bar)."""
    cur: dict | None = node
    while cur is not None and cur["id"] != table_id:
        if cur["kind"]["type"] not in ("cell", "table") and (_painted(cur) or cur["text"]) and any(by_id[a]["kind"]["type"] == "cell" for a in _ancestors(by_id, cur)):
            return True
        cur = by_id.get(cur["parent"]) if cur["parent"] else None
    return False


def _ancestors(by_id: dict[str, dict], node: dict):
    cur = node
    while cur["parent"] is not None and cur["parent"] in by_id:
        cur = by_id[cur["parent"]]
        yield cur["id"]


def _table_of(by_id: dict[str, dict], node: dict) -> str | None:
    cur = node
    while cur["parent"] is not None and cur["parent"] in by_id:
        cur = by_id[cur["parent"]]
        if cur["kind"]["type"] == "table":
            return cur["id"]
    return None
