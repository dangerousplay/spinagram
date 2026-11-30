"""HTML: one self-contained page per diagram (inline SVG with its fonts, CSS and a little JavaScript, no external
requests, works from ``file://``). Drag to pan, wheel or buttons to zoom, links in the SVG stay clickable. Homelab
diagrams add a service search (press ``/``): picking a result zooms to that service's card and highlights it."""
from __future__ import annotations

import html
import json
from pathlib import Path
from typing import Sequence

from .. import rust
from ..scene import Scene
from .svg import to_svg

_CSS = """
*{box-sizing:border-box}html,body{margin:0;height:100%;background:var(--bg);color:var(--fg);
font:14px/1.4 system-ui,-apple-system,"Segoe UI",sans-serif}
header{position:fixed;top:0;left:0;right:0;z-index:2;display:flex;gap:8px;align-items:center;padding:8px 12px;
background:var(--bar);border-bottom:1px solid var(--line)}
header b{margin-right:auto;font-size:15px}
input{width:min(360px,40vw);padding:6px 10px;border-radius:8px;border:1px solid var(--line);background:var(--bg);
color:var(--fg)}
button{min-width:34px;padding:6px 10px;border-radius:8px;border:1px solid var(--line);background:var(--bg);
color:var(--fg);cursor:pointer}
#view{position:fixed;inset:49px 0 0 0;overflow:hidden;cursor:grab;touch-action:none}
#view.drag{cursor:grabbing}
#stage{transform-origin:0 0;will-change:transform}
#stage svg{display:block}
#results{position:fixed;z-index:3;top:46px;right:12px;width:min(460px,92vw);max-height:60vh;overflow:auto;margin:0;
padding:4px;list-style:none;background:var(--bar);border:1px solid var(--line);border-radius:10px}
#results li{padding:6px 10px;border-radius:6px;cursor:pointer}
#results li.on,#results li:hover{background:var(--line)}
#results small{display:block;opacity:.7}
.hit>*{stroke:#ffd33d!important;stroke-width:4px!important}
"""

_JS = r"""
const view=document.getElementById('view'),stage=document.getElementById('stage'),svg=stage.querySelector('svg');
const W=+svg.getAttribute('width'),H=+svg.getAttribute('height');
let s=1,tx=0,ty=0;
function apply(){stage.style.transform=`translate(${tx}px,${ty}px) scale(${s})`}
function fit(){const r=view.getBoundingClientRect();s=Math.min(r.width/W,r.height/H);tx=(r.width-W*s)/2;ty=(r.height-H*s)/2;apply()}
function zoom(f,cx,cy){const r=view.getBoundingClientRect();cx??=r.width/2;cy??=r.height/2;
 const n=Math.min(8,Math.max(0.05,s*f));tx=cx-(cx-tx)*n/s;ty=cy-(cy-ty)*n/s;s=n;apply()}
view.addEventListener('wheel',e=>{e.preventDefault();const r=view.getBoundingClientRect();
 zoom(Math.exp(-e.deltaY*0.0015),e.clientX-r.left,e.clientY-r.top)},{passive:false});
let drag=null,moved=0;
view.addEventListener('pointerdown',e=>{drag={x:e.clientX,y:e.clientY,tx,ty};moved=0;view.classList.add('drag')});
addEventListener('pointermove',e=>{if(!drag)return;const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
 moved=Math.max(moved,Math.abs(dx)+Math.abs(dy));if(moved>3){tx=drag.tx+dx;ty=drag.ty+dy;apply()}});
addEventListener('pointerup',()=>{drag=null;view.classList.remove('drag')});
view.addEventListener('click',e=>{if(moved>3){e.preventDefault();e.stopPropagation()}},true);
document.querySelectorAll('[data-z]').forEach(b=>b.onclick=()=>{const z=b.dataset.z;
 z==='fit'?fit():zoom(z==='in'?1.4:1/1.4)});
function focus(id){const el=svg.querySelector(`[data-id="${CSS.escape(id)}"]`);if(!el)return false;
 const b=el.getBBox(),r=view.getBoundingClientRect();s=Math.min(2,Math.min(r.width/(b.width+160),r.height/(b.height+160)));
 tx=r.width/2-(b.x+b.width/2)*s;ty=r.height/2-(b.y+b.height/2)*s;apply();
 el.classList.add('hit');setTimeout(()=>el.classList.remove('hit'),2400);return true}
const q=document.getElementById('q'),list=document.getElementById('results');
if(q){let sel=0,found=[];
 function show(){const t=q.value.trim().toLowerCase();list.innerHTML='';sel=0;
  found=t?SERVICES.filter(x=>[x.name,x.host,x.guest,x.server,x.vlan].join(' ').toLowerCase().includes(t)).slice(0,50):[];
  list.hidden=!found.length;found.forEach((x,i)=>{const li=document.createElement('li');
   li.innerHTML=`<b></b><small></small>`;li.firstChild.textContent=x.name+(x.host?'  '+x.host:'');
   li.lastChild.textContent=[x.guest,x.server,x.vlan].filter(Boolean).join(' · ');
   li.onclick=()=>{focus(x.target);list.hidden=true};if(i===0)li.className='on';list.appendChild(li)})}
 q.addEventListener('input',show);
 q.addEventListener('keydown',e=>{const items=list.children;if(!items.length)return;
  if(e.key==='ArrowDown'||e.key==='ArrowUp'){items[sel].className='';sel=(sel+(e.key==='ArrowDown'?1:items.length-1))%items.length;
   items[sel].className='on';e.preventDefault()}
  if(e.key==='Enter'){focus(found[sel].target);list.hidden=true}
  if(e.key==='Escape'){list.hidden=true;q.blur()}});
 addEventListener('keydown',e=>{if(e.key==='/'&&document.activeElement!==q){e.preventDefault();q.focus();q.select()}})}
addEventListener('resize',fit);fit();
"""


def _luminance(hex_: str) -> float:
    h = hex_.lstrip("#")
    if len(h) != 6:
        return 1.0
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def to_html(scene: Scene, fonts: str = "subset") -> str:
    """The page for ``scene``. Services for the search come from ``scene.data["homelab"]["services"]``."""
    services = (scene.data.get("homelab") or {}).get("services") or []
    return page(to_svg(scene, fonts=fonts), scene.title or scene.id, str(scene.background), services)


def page(svg: str, title: str, background: str, services: list) -> str:
    """The page around a drawn ``svg``: the Rust writer (``spinagram-core::html``) when the core is active, else
    :func:`_page`; both give the same bytes."""
    core = rust.core()
    if core is not None and hasattr(core, "html_page"):
        return core.html_page(svg, title, background, json.dumps(services))
    return _page(svg, title, background, services)


def _page(svg: str, title: str, background: str, services: list) -> str:
    bg = background if background.startswith("#") else "#ffffff"
    dark = _luminance(bg) < 0.4
    colours = (f"--bg:{bg};--fg:{'#e6edf3' if dark else '#1f2937'};--bar:{'#111821' if dark else '#f3f4f6'};"
               f"--line:{'#253042' if dark else '#d1d5db'}")
    search = ('<input id="q" type="search" placeholder="Search services  ( / )" aria-label="Search services">'
              if services else "")
    data = json.dumps(services or [], ensure_ascii=False).replace("</", "<\\/")
    title = html.escape(title)
    return (f'<!doctype html>\n<html lang="en"><head><meta charset="utf-8">'
            f'<meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>'
            f"<style>:root{{{colours}}}{_CSS}</style></head><body>"
            f'<header><b>{title}</b>{search}<button data-z="out" title="Zoom out">−</button>'
            f'<button data-z="in" title="Zoom in">+</button><button data-z="fit" title="Fit">Fit</button></header>'
            f'<div id="view"><div id="stage">{svg}</div></div><ul id="results" hidden></ul>'
            f"<script>const SERVICES={data};{_JS}</script></body></html>\n")


class HtmlBackend:
    name = "html"

    def __init__(self, fonts: str = "subset"):
        self.fonts = fonts

    def render(self, scenes: Sequence[Scene], out_dir: Path) -> list[Path]:
        out_dir.mkdir(parents=True, exist_ok=True)
        paths = []
        for sc in scenes:
            dst = out_dir / f"{sc.slug}.html"
            dst.write_text(to_html(sc, self.fonts), encoding="utf-8")
            paths.append(dst)
        return paths
