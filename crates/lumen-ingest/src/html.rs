use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use std::sync::LazyLock;

static BLANKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").expect("blank regex"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\r\n]+").expect("space regex"));

const SKIP: &[&str] = &[
    "script", "style", "nav", "noscript", "svg", "head", "footer", "button", "form",
];
const SKIP_ROLES: &[&str] = &["navigation", "banner", "contentinfo", "search"];
const CONTENT_ROOTS: &[&str] = &["main", "[role=main]", "article", "body"];
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "main",
    "ul",
    "ol",
    "table",
    "tr",
    "blockquote",
    "dl",
    "dt",
    "dd",
    "header",
    "aside",
    "figure",
];

pub fn to_text(html: &str) -> (String, Option<String>) {
    let doc = Html::parse_document(html);
    let title = Selector::parse("title")
        .ok()
        .and_then(|s| doc.select(&s).next())
        .map(|t| collapse(&t.text().collect::<String>()))
        .filter(|t| !t.is_empty());
    let mut out = String::new();
    let root = CONTENT_ROOTS
        .iter()
        .filter_map(|css| Selector::parse(css).ok())
        .find_map(|s| doc.select(&s).next())
        .unwrap_or(doc.root_element());
    walk(root, &mut out);
    let text = BLANKS.replace_all(out.trim(), "\n\n").to_string();
    (text, title)
}

fn collapse(s: &str) -> String {
    SPACES.replace_all(s, " ").trim().to_string()
}

fn skipped(e: &scraper::node::Element) -> bool {
    SKIP.contains(&e.name())
        || e.attr("role").is_some_and(|r| SKIP_ROLES.contains(&r))
        || e.has_class("headerlink", scraper::CaseSensitivity::AsciiCaseInsensitive)
}

fn inline_text(el: ElementRef) -> String {
    let mut out = String::new();
    walk(el, &mut out);
    collapse(&out)
}

fn walk(el: ElementRef, out: &mut String) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => {
                let text = SPACES.replace_all(t, " ");
                if out.ends_with(['\n', ' ']) || out.is_empty() {
                    out.push_str(text.trim_start());
                } else {
                    out.push_str(&text);
                }
            }
            Node::Element(e) => {
                let Some(child_el) = ElementRef::wrap(child) else {
                    continue;
                };
                let name = e.name();
                if skipped(e) {
                    continue;
                }
                match name {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let level = name[1..].parse::<usize>().unwrap_or(1);
                        let text = inline_text(child_el);
                        out.push_str(&format!("\n\n{} {}\n\n", "#".repeat(level), text));
                    }
                    "pre" => {
                        let code: String = child_el.text().collect();
                        out.push_str(&format!("\n\n```\n{}\n```\n\n", code.trim_end()));
                    }
                    "br" => out.push('\n'),
                    "li" => {
                        let mut item = String::new();
                        walk(child_el, &mut item);
                        out.push_str("\n- ");
                        out.push_str(item.trim_start());
                    }
                    "code" => {
                        out.push('`');
                        out.push_str(&child_el.text().collect::<String>());
                        out.push('`');
                    }
                    _ if BLOCKS.contains(&name) => {
                        out.push_str("\n\n");
                        walk(child_el, out);
                        out.push_str("\n\n");
                    }
                    _ => walk(child_el, out),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_structure_and_drops_scripts() {
        let html = "<html><head><title>Doc</title></head><body><nav>menu</nav><h1>Intro</h1><p>Hello   <b>world</b>.</p><script>x()</script><pre>let a = 1;\nlet b = 2;</pre><ul><li>one</li><li>two</li></ul></body></html>";
        let (text, title) = to_text(html);
        assert_eq!(title.as_deref(), Some("Doc"));
        assert!(text.starts_with("# Intro"));
        assert!(text.contains("Hello world."));
        assert!(text.contains("```\nlet a = 1;\nlet b = 2;\n```"));
        assert!(text.contains("- one"));
        assert!(!text.contains("menu") && !text.contains("x()"));
    }

    #[test]
    fn reads_the_main_content_without_site_chrome() {
        let html = r#"<body><div role="navigation">index | modules</div><div class="sphinxsidebar" role="search">Quick search</div><div role="main"><h1>Classes<a class="headerlink" href="c">¶</a></h1><p>Classes bundle data.</p></div><div role="contentinfo">Copyright</div></body>"#;
        let (text, _) = to_text(html);
        assert_eq!(text, "# Classes\n\nClasses bundle data.");
    }

    #[test]
    fn list_items_holding_paragraphs_stay_on_the_bullet() {
        let (text, _) =
            to_text("<main><ul><li><p>First point.</p></li><li><p>Second.</p></li></ul></main>");
        assert_eq!(text, "- First point.\n\n- Second.");
    }
}
