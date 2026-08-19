use time::OffsetDateTime;
use topcoat::{
    Result,
    context::Cx,
    view::{NodeViewParts, PartsWriter, View, view},
};

use crate::{components::avatar::avatar, repo::comments::Comment};

/// same author always maps to the same hue
pub fn avatar_color(author: &str) -> String {
    let hash = author.bytes().fold(5381u32, |h, b| {
        h.wrapping_mul(33).wrapping_add(u32::from(b))
    });
    format!("oklch(0.6 0.1 {})", hash % 360)
}

pub const MAX_TITLE: usize = 300;
pub const MAX_URL: usize = 2048;
pub const MAX_BODY: usize = 20_000;

/// chars, not bytes, so limits mean the same in every alphabet
pub fn over_limit(value: &str, max: usize) -> bool {
    value.chars().count() > max
}

/// http/https only; anything else becomes an executable href
pub fn sanitize_url(input: &str) -> Option<String> {
    let url = input.trim();
    let (scheme, rest) = url.split_once("://")?;
    let is_web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    let has_host = rest
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|host| !host.is_empty());
    (is_web && has_host).then(|| url.to_owned())
}

pub fn domain_of(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

pub fn time_ago(at: OffsetDateTime) -> String {
    let elapsed = OffsetDateTime::now_utc() - at;
    if elapsed.is_negative() {
        return "just now".to_owned();
    }
    let secs = elapsed.whole_seconds().unsigned_abs();
    if secs < 60 {
        "just now".to_owned()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86400)
    }
}

/// user-authored markdown, rendered to sanitized html
pub struct Markdown<'a>(pub &'a str);

impl NodeViewParts for Markdown<'_> {
    fn into_view_parts(self, _cx: &Cx, parts: &mut PartsWriter<'_>) {
        parts.push_str_unescaped(render_markdown(self.0));
    }
}

/// pulldown-cmark passes raw html through and does not restrict link schemes,
/// so its output must be sanitized before it is written unescaped
fn render_markdown(source: &str) -> String {
    let options = pulldown_cmark::Options::ENABLE_TABLES
        | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
        | pulldown_cmark::Options::ENABLE_FOOTNOTES;
    let parser = pulldown_cmark::Parser::new_ext(source, options);

    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);

    ammonia::Builder::default()
        .link_rel(Some("nofollow noopener noreferrer"))
        .clean(&html)
        .to_string()
}

/// recursive call is boxed because rust rejects unboxed recursion in async fn
pub async fn render_comments(cx: &Cx, comments: &[Comment], parent_id: Option<i64>) -> Result {
    let children: Vec<&Comment> = comments
        .iter()
        .filter(|comment| comment.parent_id == parent_id)
        .collect();

    let mut rendered: Vec<(&Comment, View)> = Vec::with_capacity(children.len());
    for comment in children {
        let subtree = Box::pin(render_comments(cx, comments, Some(comment.id))).await?;
        rendered.push((comment, subtree));
    }

    view! {
        cx =>
        for (comment, subtree) in rendered {
            <div class="mt-3 border-l border-border pl-3">
                <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
                    avatar(name: comment.author.clone())
                    (comment.author.clone()) " - " (time_ago(comment.created_at))
                </p>
                <div class="markdown mt-1 text-sm">(Markdown(&comment.body))</div>
                (subtree)
            </div>
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{render_markdown, sanitize_url};

    #[test]
    fn rejects_non_web_urls() {
        for input in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox",
            "//evil.example",
            "https://",
            "not a url",
            "",
        ] {
            assert_eq!(sanitize_url(input), None, "should reject {input:?}");
        }
    }

    #[test]
    fn accepts_web_urls() {
        assert_eq!(
            sanitize_url("  https://example.com/a?b=1#c  "),
            Some("https://example.com/a?b=1#c".to_owned())
        );
        assert_eq!(
            sanitize_url("HTTP://example.com"),
            Some("HTTP://example.com".to_owned())
        );
    }

    #[test]
    fn strips_script_and_event_handlers() {
        let html = render_markdown("<script>alert(1)</script><img src=x onerror=alert(1)>");
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("onerror"), "{html}");
        assert!(!html.contains("alert(1)"), "{html}");
    }

    #[test]
    fn strips_dangerous_link_schemes() {
        for source in [
            "[click](javascript:alert(1))",
            "[click](data:text/html;base64,PHNjcmlwdD4=)",
            "[click](vbscript:msgbox)",
        ] {
            let html = render_markdown(source);
            assert!(!html.contains("javascript:"), "{source} -> {html}");
            assert!(!html.contains("data:"), "{source} -> {html}");
            assert!(!html.contains("vbscript:"), "{source} -> {html}");
        }
    }

    #[test]
    fn keeps_ordinary_markdown() {
        let html = render_markdown("**bold** and [a link](https://example.com)\n\n- one\n- two");
        assert!(html.contains("<strong>bold</strong>"), "{html}");
        assert!(html.contains("href=\"https://example.com\""), "{html}");
        assert!(html.contains("<li>one</li>"), "{html}");
    }

    #[test]
    fn keeps_tables_and_code_blocks() {
        let html = render_markdown("| a | b |\n| - | - |\n| 1 | 2 |\n\n```rust\nfn main() {}\n```");
        assert!(html.contains("<table>"), "{html}");
        assert!(html.contains("<code"), "{html}");
    }

    #[test]
    fn marks_outbound_links() {
        let html = render_markdown("[x](https://example.com)");
        assert!(html.contains("nofollow"), "{html}");
        assert!(html.contains("noopener"), "{html}");
    }
}
