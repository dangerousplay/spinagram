//! Orca chat output (port of `backends/orca.py`): the file names, the page that shows a drawn SVG inline in an
//! Orca agent chat, and the `::orca-visual` line that puts it in the reply. Byte-identical to the Python writer.

use sha2::{Digest, Sha256};

use crate::pyfmt::attr;

/// Longest page Orca shows (512 KB).
pub const MAX_PAGE: usize = 512 * 1024;
/// Largest local image Orca fills in (8 MB).
pub const MAX_IMAGE: usize = 8 * 1024 * 1024;
/// Most visuals Orca shows in one reply.
pub const MAX_PER_REPLY: usize = 8;
/// Folder under the scratch folder that holds the SVGs.
pub const SUBDIR: &str = "spinagram";

const PAGE_HEAD: &str = "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>";
const PAGE_STYLE: &str = "</title><style>\n\
body{margin:0;background:var(--background,#fff);color:var(--foreground,#171717);font-family:var(--font-sans,system-ui,sans-serif)}\n\
.spg-frame{background:";
const PAGE_STYLE_REST: &str = ";border-radius:var(--radius,8px);padding:16px}\n\
.spg-frame img{display:block;width:100%;height:auto}\n\
.spg-caption{margin:6px 0 0;font-size:12px;color:var(--muted-foreground,#6b7280)}\n\
</style></head><body>\n<div class=\"spg-frame\"><img src=\"";

/// Python's `str.isspace()`: Unicode `White_Space` plus the four ASCII separators U+001C..U+001F.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// A file name Orca accepts: letters, digits, `.`, `_` and `-`
/// (`re.sub(r"[^A-Za-z0-9._-]+", "-", text).strip("-.") or "diagram"`).
#[must_use]
pub fn safe_name(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_run = false;
    for c in text.chars() {
        if allowed(c) {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() { "diagram".to_owned() } else { trimmed.to_owned() }
}

/// `<safe slug>-<first 8 hex digits of the SVG's SHA-256>`: a new name for every new drawing.
#[must_use]
pub fn stem(slug: &str, svg: &[u8]) -> String {
    let digest = Sha256::digest(svg);
    let [a, b, c, d, ..] = digest.as_slice() else { unreachable!("SHA-256 has 32 bytes") };
    format!("{}-{a:02x}{b:02x}{c:02x}{d:02x}", safe_name(slug))
}

/// The reply line that shows a page (`file` is the bare file name, never a path).
#[must_use]
pub fn directive(file: &str, title: &str) -> String {
    let replaced = title.replace('"', "'");
    let clean: Vec<&str> = replaced.split(py_space).filter(|w| !w.is_empty()).collect();
    format!("::orca-visual{{file=\"{file}\" title=\"{}\"}}", clean.join(" "))
}

/// The page that shows the SVG at `src` (relative to the page). An empty `title` falls back to `id`, an empty
/// `background` to white; `width` and `height` round half to even, like Python's `round`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn page(title: &str, id: &str, src: &str, background: &str, width: f64, height: f64) -> String {
    let title = attr(if title.is_empty() { id } else { title });
    let background = attr(if background.is_empty() { "#ffffff" } else { background });
    let caption = attr(&format!("{id} · spinagram"));
    let (w, h) = (width.round_ties_even() as i64, height.round_ties_even() as i64);
    format!(
        "{PAGE_HEAD}{title}{PAGE_STYLE}{background}{PAGE_STYLE_REST}{}\" alt=\"{title}\" width=\"{w}\" height=\"{h}\"></div>\n\
<p class=\"spg-caption\">{caption}</p>\n</body></html>\n",
        attr(src)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected strings come from running the Python writer (backends/orca.py).
    #[test]
    fn safe_names() {
        assert_eq!(safe_name("EX2 — when/why?"), "EX2-when-why");
        assert_eq!(safe_name("///"), "diagram");
        assert_eq!(safe_name(".a..b-"), "a..b");
        assert_eq!(safe_name("日本"), "diagram");
    }

    #[test]
    fn directives() {
        assert_eq!(directive("a-1.html", "Say \"hi\"\nnow"), "::orca-visual{file=\"a-1.html\" title=\"Say 'hi' now\"}");
        assert_eq!(directive("a.html", " x\u{1f}y\u{3000}z "), "::orca-visual{file=\"a.html\" title=\"x y z\"}");
    }

    #[test]
    fn stems_hash_the_svg() {
        // hashlib.sha256(b"<svg/>").hexdigest()[:8]
        assert_eq!(stem("Q01 web", b"<svg/>"), "Q01-web-d4dc5666");
    }

    #[test]
    fn page_rounds_half_to_even_and_escapes() {
        let p = page("", "A&B", "spinagram/x.svg", "", 2.5, 3.5);
        assert!(p.contains("<title>A&amp;B</title>"));
        assert!(p.contains("width=\"2\" height=\"4\""));
        assert!(p.contains(".spg-frame{background:#ffffff;"));
        assert!(p.contains("A&amp;B · spinagram"));
    }
}
