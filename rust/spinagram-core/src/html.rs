//! The HTML page around a drawn diagram (port of `backends/html.py`): one self-contained page with the SVG inline,
//! pan and zoom, and (for homelab diagrams) a service search. Byte-identical to the Python writer.

use std::fmt::Write as _;

use serde::Serialize;
use serde_json::ser::{Formatter, Serializer};

use crate::pyfmt;

const CSS: &str = r#"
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
"#;

const JS: &str = r#"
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
"#;

/// `0.2126 r + 0.7152 g + 0.0722 b` over the sRGB channels as written (no linearisation), like `html._luminance`;
/// anything but `#rrggbb` counts as white.
fn luminance(hex: &str) -> f64 {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 || !h.is_char_boundary(2) || !h.is_char_boundary(4) {
        return 1.0;
    }
    let ch = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map(|v| f64::from(v) / 255.0);
    match (ch(0), ch(2), ch(4)) {
        (Some(r), Some(g), Some(b)) => 0.2126 * r + 0.7152 * g + 0.0722 * b,
        // int(..., 16) raises in Python; a broken colour never reaches the page there either
        _ => 1.0,
    }
}

/// A JSON value that keeps object keys in input order (`serde_json::Value` sorts them; Python's `json` keeps them).
#[derive(Debug)]
enum Json {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl<'de> serde::Deserialize<'de> for Json {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Json;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }
            fn visit_none<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }
            fn visit_bool<E>(self, b: bool) -> Result<Json, E> {
                Ok(Json::Bool(b))
            }
            fn visit_i64<E>(self, n: i64) -> Result<Json, E> {
                Ok(Json::Number(n.into()))
            }
            fn visit_u64<E>(self, n: u64) -> Result<Json, E> {
                Ok(Json::Number(n.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, n: f64) -> Result<Json, E> {
                serde_json::Number::from_f64(n).map(Json::Number).ok_or_else(|| E::custom("non-finite number"))
            }
            fn visit_str<E>(self, s: &str) -> Result<Json, E> {
                Ok(Json::String(s.to_owned()))
            }
            fn visit_string<E>(self, s: String) -> Result<Json, E> {
                Ok(Json::String(s))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut a: A) -> Result<Json, A::Error> {
                let mut out = Vec::new();
                while let Some(v) = a.next_element()? {
                    out.push(v);
                }
                Ok(Json::Array(out))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut a: A) -> Result<Json, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = a.next_entry()? {
                    out.push((k, v));
                }
                Ok(Json::Object(out))
            }
        }
        d.deserialize_any(V)
    }
}

impl Serialize for Json {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            Json::Null => s.serialize_unit(),
            Json::Bool(b) => s.serialize_bool(*b),
            Json::Number(n) => n.serialize(s),
            Json::String(v) => s.serialize_str(v),
            Json::Array(xs) => {
                let mut q = s.serialize_seq(Some(xs.len()))?;
                for x in xs {
                    q.serialize_element(x)?;
                }
                q.end()
            }
            Json::Object(kv) => {
                let mut m = s.serialize_map(Some(kv.len()))?;
                for (k, v) in kv {
                    m.serialize_entry(k, v)?;
                }
                m.end()
            }
        }
    }
}

/// `json.dumps(value, ensure_ascii=False)`: `", "` between items, `": "` after keys.
struct PyJson;

impl Formatter for PyJson {
    fn begin_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        w.write_all(b": ")
    }
}

fn py_dumps(value: &Json) -> String {
    let mut buf = Vec::new();
    let mut ser = Serializer::with_formatter(&mut buf, PyJson);
    // serialising into memory cannot fail
    value.serialize(&mut ser).expect("JSON value serialises");
    String::from_utf8(buf).expect("serde_json writes UTF-8")
}

/// The services JSON as the page embeds it: Python's `json.dumps` layout, keys in input order; anything but a
/// non-empty array is `[]` (no search box).
fn services_data(services_json: &str) -> Option<String> {
    match serde_json::from_str::<Json>(services_json) {
        Ok(v @ Json::Array(_)) if matches!(&v, Json::Array(a) if !a.is_empty()) => Some(py_dumps(&v)),
        _ => None,
    }
}

/// The page for a drawn `svg`. `background` is the scene's canvas colour, `services_json` the homelab service list
/// (`scene.data["homelab"]["services"]` as JSON text, keys in order; empty, null or invalid: no search box).
#[must_use]
pub fn page(svg: &str, title: &str, background: &str, services_json: &str) -> String {
    let bg = if background.starts_with('#') { background } else { "#ffffff" };
    let dark = luminance(bg) < 0.4;
    let colours = format!(
        "--bg:{bg};--fg:{};--bar:{};--line:{}",
        if dark { "#e6edf3" } else { "#1f2937" },
        if dark { "#111821" } else { "#f3f4f6" },
        if dark { "#253042" } else { "#d1d5db" },
    );
    let data = services_data(services_json);
    let search = if data.is_some() {
        r#"<input id="q" type="search" placeholder="Search services  ( / )" aria-label="Search services">"#
    } else {
        ""
    };
    let data = data.unwrap_or_else(|| "[]".to_owned()).replace("</", "<\\/");
    let title = pyfmt::attr(title);
    let mut out = String::with_capacity(svg.len() + CSS.len() + JS.len() + data.len() + 1024);
    // writing to a String cannot fail
    let _ = write!(
        out,
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title>\
         <style>:root{{{colours}}}{CSS}</style></head><body>\
         <header><b>{title}</b>{search}<button data-z=\"out\" title=\"Zoom out\">\u{2212}</button>\
         <button data-z=\"in\" title=\"Zoom in\">+</button><button data-z=\"fit\" title=\"Fit\">Fit</button></header>\
         <div id=\"view\"><div id=\"stage\">{svg}</div></div><ul id=\"results\" hidden></ul>\
         <script>const SERVICES={data};{JS}</script></body></html>\n"
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_matches_python_separators() {
        assert_eq!(services_data(r#"[{"b":1,"a":[null,"é</x",true,2.5]}]"#).unwrap(),
                   r#"[{"b": 1, "a": [null, "é</x", true, 2.5]}]"#);
        assert_eq!(services_data("[]"), None);
        assert_eq!(services_data("{}"), None);
    }

    #[test]
    fn dark_and_light_backgrounds() {
        assert!(page("<svg/>", "t", "#0b0f15", "null").contains("--fg:#e6edf3"));
        assert!(page("<svg/>", "t", "white", "").contains("--bg:#ffffff;--fg:#1f2937"));
    }

    #[test]
    fn search_only_with_services() {
        let none = page("<svg/>", "t", "#fff", "[]");
        assert!(!none.contains(r#"id="q""#) && none.contains("const SERVICES=[];"));
        let some = page("<svg/>", "a & b", "#fff", r#"[{"name": "x"}]"#);
        assert!(some.contains(r#"id="q""#) && some.contains("<title>a &amp; b</title>"));
    }
}
