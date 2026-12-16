use pulldown_cmark::{html, Event, Options, Parser, Tag, TagEnd};
use std::fs;
use std::path::Path;

pub(super) const MAX_MARKDOWN_BYTES: u64 = 8 * 1024 * 1024;

/// The whole file as UTF-8 text, or `None` when it is too large, not UTF-8 or unreadable.
pub(super) fn read_source(path: &Path) -> Option<String> {
    if fs::metadata(path).ok()?.len() > MAX_MARKDOWN_BYTES {
        return None;
    }
    let text = String::from_utf8(fs::read(path).ok()?).ok()?;
    Some(match text.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

pub(super) fn render_html(source: &str, allow_remote_images: bool) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut body = String::new();
    let blocks = Parser::new_ext(source, options).flat_map(|event| match event {
        Event::Start(Tag::Table(_) | Tag::CodeBlock(_)) => [
            Some(Event::Html(r#"<div class="scroll" tabindex="0">"#.into())),
            Some(event),
        ],
        Event::End(TagEnd::Table | TagEnd::CodeBlock) => {
            [Some(event), Some(Event::Html("</div>\n".into()))]
        }
        _ => [Some(event), None],
    });
    html::push_html(&mut body, blocks.flatten());
    // No 'self': WebKit lets it match remote images in a document loaded from a file URL.
    let remote = if allow_remote_images { " https:" } else { "" };
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src file: data:{remote}; style-src 'unsafe-inline'; form-action 'none'\">\
         <style>{STYLE}</style></head><body>\n{body}</body></html>\n"
    )
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Navigation {
    Stay,
    OpenInBrowser,
    OpenInMoru,
    Block,
}

/// What to do with a navigation in the rendered document, loaded from `document` (the
/// file's folder) for the markdown `file`. Documents are untrusted, so clicks only reach web
/// and mail links or Moru itself, and the page never replaces itself.
pub(super) fn navigation(clicked: bool, target: &str, document: &str, file: &str) -> Navigation {
    let (path, fragment) = match target.split_once('#') {
        Some((path, _)) => (path, true),
        None => (target, false),
    };
    let scheme = target
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match (clicked, scheme.as_str()) {
        (false, "about") => Navigation::Stay,
        (false, _) if target == document => Navigation::Stay,
        (true, _) if path == document && fragment => Navigation::Stay,
        // Headings have no ids, and loading the file's own URL would replace the rendering.
        (true, _) if path == document || path == file => Navigation::Block,
        (true, "http" | "https" | "mailto") => Navigation::OpenInBrowser,
        (true, "file") => Navigation::OpenInMoru,
        _ => Navigation::Block,
    }
}

pub(super) const STYLE: &str = "
:root { color-scheme: light dark; --paper: #f7f6f2; --ink: #1c1b1a; --quiet: #5e5248;
        --rule: rgba(94, 82, 72, .22); --well: #eeede8; --indigo: #2f4b7c; --selection: #c8d5ea; }
@media (prefers-color-scheme: dark) {
  :root { --paper: #171615; --ink: #ece9e4; --quiet: #a69a8e;
          --rule: rgba(166, 154, 142, .24); --well: #22201e; --indigo: #6d8ece; --selection: #364761; }
}
@media (prefers-contrast: more) {
  :root { --quiet: var(--ink); --rule: var(--ink); }
}
@media (prefers-contrast: more) and (prefers-color-scheme: dark) {
  :root { --indigo: #85a6e4; }
}
html { background: var(--paper); color: var(--ink); }
body { font: 15px/1.65 -apple-system, sans-serif; max-width: 72ch; margin: 0 auto;
       padding: clamp(20px, 4vw, 36px) clamp(16px, 5vw, 40px) 48px; overflow-wrap: anywhere; }
body > :first-child { margin-top: 0; }
::selection { color: var(--ink); background: var(--selection); }
:focus-visible { outline: 2px solid var(--indigo); outline-offset: 3px; }
a { color: var(--indigo); text-underline-offset: .2em; }
a:hover { text-decoration-thickness: 2px; }
h1, h2, h3, h4, h5, h6 { line-height: 1.3; margin: 1.55em 0 .5em; text-wrap: pretty; word-break: keep-all; }
h1, h2 { letter-spacing: -.02em; border-bottom: 1px solid var(--rule); padding-bottom: .32em; }
h1 { font-size: clamp(1.6em, 4vw, 2em); line-height: 1.25; }
h2 { font-size: 1.4em; }
h3 { font-size: 1.18em; }
h4, h5, h6 { font-size: 1em; }
h5, h6 { color: var(--quiet); }
p, ol, ul, blockquote, .scroll { margin: 0 0 1.1em; }
p, li, blockquote { word-break: keep-all; text-wrap: pretty; }
ul, ol { padding-inline-start: 1.6em; }
li + li { margin-top: .25em; }
li > ul, li > ol { margin: .25em 0 0; }
li:has(> input[type=checkbox]) { list-style: none; }
li:has(> input[type=checkbox]) > input[type=checkbox] { margin: 0 .45em 0 -1.35em; vertical-align: middle; }
blockquote { padding-inline-start: 1em; color: var(--quiet); border-inline-start: 2px solid var(--rule); }
hr { margin: 2em 0; border: 0; border-top: 1px solid var(--rule); }
img { max-width: 100%; height: auto; }
.scroll { overflow: auto; }
code, pre { font-family: ui-monospace, Menlo, monospace; background: var(--well); border-radius: 6px; }
code { font-size: .88em; padding: .14em .34em; }
pre { font-size: 13px; line-height: 1.6; padding: 12px 16px; overflow: auto; }
pre code { font-size: inherit; padding: 0; background: none; }
.scroll > pre { margin: 0; min-width: max-content; box-sizing: border-box; }
table { width: 100%; border-spacing: 0; font-size: 14px; line-height: 1.48; font-variant-numeric: tabular-nums; }
th, td { border-bottom: 1px solid var(--rule); padding: 8px 12px; text-align: start; vertical-align: top; }
th { color: var(--quiet); background: var(--well); font-weight: 600; }
.scroll th, .scroll td { min-width: 5em; }
@media (max-width: 420px) {
  th, td { padding: 7px 9px; }
  .scroll > pre { padding: 10px 12px; }
}
";

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Sample(PathBuf);

    impl Sample {
        fn new(bytes: &[u8]) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let name = format!(
                "moru-md-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            File::create_new(&path).unwrap().write_all(bytes).unwrap();
            Self(path)
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    const DOC: &str = "file:///a/b/";
    const FILE: &str = "file:///a/b/README.md";

    fn nav(clicked: bool, target: &str) -> Navigation {
        navigation(clicked, target, DOC, FILE)
    }

    #[test]
    fn clicked_links_open_only_safe_targets() {
        assert_eq!(nav(true, "file:///a/b/#sec"), Navigation::Stay);
        assert_eq!(nav(true, "https://example.com/"), Navigation::OpenInBrowser);
        assert_eq!(nav(true, "HTTP://example.com/"), Navigation::OpenInBrowser);
        assert_eq!(nav(true, "mailto:a@b.c"), Navigation::OpenInBrowser);
        assert_eq!(nav(true, "file:///a/b/other.md"), Navigation::OpenInMoru);
        assert_eq!(
            nav(true, "file:///a/b/setup.command"),
            Navigation::OpenInMoru
        );
        assert_eq!(nav(true, "smb://host/share"), Navigation::Block);
        assert_eq!(nav(true, "x-custom:run"), Navigation::Block);
    }

    #[test]
    fn links_to_the_page_itself_do_not_replace_it() {
        assert_eq!(nav(true, "file:///a/b/"), Navigation::Block);
        assert_eq!(nav(true, "file:///a/b/README.md"), Navigation::Block);
        assert_eq!(nav(true, "file:///a/b/README.md#usage"), Navigation::Block);
    }

    #[test]
    fn page_cannot_navigate_itself_away() {
        assert_eq!(nav(false, DOC), Navigation::Stay);
        assert_eq!(nav(false, "about:blank"), Navigation::Stay);
        assert_eq!(nav(false, "https://example.com/"), Navigation::Block);
        assert_eq!(nav(false, "file:///etc/other.html"), Navigation::Block);
    }

    #[test]
    fn renders_gfm_blocks() {
        let html = render_html(
            "# 제목\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] 끝\n\n~~취소~~\n",
            true,
        );
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<h1>제목</h1>"));
        assert!(html.contains("<table>"));
        assert!(html.contains(r#"type="checkbox""#));
        assert!(html.contains("<del>취소</del>"));
    }

    #[test]
    fn keyboard_users_can_focus_wide_blocks_without_changing_their_contents() {
        let html = render_html(
            "표\n\n| 값 |\n|---:|\n| 42 |\n\n```html\n<table>한글</table>\n```\n\n`inline`",
            false,
        );
        assert_eq!(html.matches(r#"tabindex="0""#).count(), 2);
        assert!(html.contains(r#"<th style="text-align: right">값</th>"#));
        assert!(html.contains(r#"<code class="language-html">&lt;table&gt;한글&lt;/table&gt;"#));
        assert!(html.contains("<p><code>inline</code></p>"));
    }

    #[test]
    fn remote_images_can_be_turned_off() {
        assert!(render_html("x", true).contains("img-src file: data: https:;"));
        assert!(render_html("x", false).contains("img-src file: data:;"));
    }

    #[test]
    fn csp_allows_only_inline_styles_and_local_or_https_images() {
        let html = render_html("x", true);
        assert!(html
            .contains("default-src 'none'; img-src file: data: https:; style-src 'unsafe-inline'"));
    }

    #[test]
    fn reads_utf8_and_strips_bom() {
        let sample = Sample::new(b"\xEF\xBB\xBF# hi");
        assert_eq!(read_source(&sample.0).as_deref(), Some("# hi"));
    }

    #[test]
    fn rejects_non_utf8() {
        let sample = Sample::new(&[0xFF, 0xFE, b'#', 0]);
        assert_eq!(read_source(&sample.0), None);
    }

    #[test]
    fn rejects_oversized_files() {
        let sample = Sample::new(b"");
        File::options()
            .write(true)
            .open(&sample.0)
            .unwrap()
            .set_len(MAX_MARKDOWN_BYTES + 1)
            .unwrap();
        assert_eq!(read_source(&sample.0), None);
    }
}
