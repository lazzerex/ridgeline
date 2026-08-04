use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use topcoat::{
    Result,
    context::Cx,
    view::{NodeViewParts, PartsWriter, View, view},
};

#[derive(Clone)]
pub struct Item {
    pub id: u64,
    pub title: String,
    /// none for a self-post; the text lives in `body`
    pub url: Option<String>,
    pub body: Option<String>,
    pub tags: Vec<&'static str>,
    pub author: String,
    pub score: u32,
    pub created_at: SystemTime,
}

impl Item {
    pub fn domain(&self) -> Option<String> {
        self.url.as_deref().map(domain_of)
    }
}

#[derive(Clone)]
pub struct Comment {
    pub id: u64,
    pub item_id: u64,
    pub parent_id: Option<u64>,
    pub author: String,
    pub body: String,
    pub created_at: SystemTime,
}

/// in-memory store held as `app_context`; resets on restart
pub struct Board {
    items: Mutex<Vec<Item>>,
    comments: Mutex<Vec<Comment>>,
    next_id: AtomicU64,
    /// identifies this process run, so stale vote cookies can be spotted
    epoch: u64,
}

impl Board {
    pub fn seeded() -> Self {
        let board = Self {
            items: Mutex::new(Vec::new()),
            comments: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            epoch: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };

        let now = SystemTime::now();
        let hours = |h: u64| now - Duration::from_secs(h * 3600);

        let show_id = board.push_item(Item {
            id: 0,
            title: "Show RL: I built this link board with Topcoat".to_owned(),
            url: None,
            body: Some(include_str!("content/dogfooding-this-board.md").to_owned()),
            tags: vec!["show", "topcoat"],
            author: "maintainer".to_owned(),
            score: 18,
            created_at: hours(2),
        });
        let intro_id = board.push_item(Item {
            id: 0,
            title: "Topcoat just shipped: a full full-stack Rust framework".to_owned(),
            url: None,
            body: Some(include_str!("content/introducing-topcoat.md").to_owned()),
            tags: vec!["topcoat", "rust"],
            author: "jscholz".to_owned(),
            score: 42,
            created_at: hours(9),
        });
        board.push_item(Item {
            id: 0,
            title: "Ask RL: thoughts on server-rendered reactivity without wasm?".to_owned(),
            url: None,
            body: Some(include_str!("content/reactivity-without-boilerplate.md").to_owned()),
            tags: ["ask", "rust"].to_vec(),
            author: "curious_rustacean".to_owned(),
            score: 27,
            created_at: hours(20),
        });
        board.push_item(Item {
            id: 0,
            title: "Tokio: a runtime for writing reliable network applications".to_owned(),
            url: Some("https://tokio.rs".to_owned()),
            body: None,
            tags: vec!["rust"],
            author: "async_fan".to_owned(),
            score: 31,
            created_at: hours(30),
        });
        board.push_item(Item {
            id: 0,
            title: "Tailwind CSS: a utility-first CSS framework".to_owned(),
            url: Some("https://tailwindcss.com".to_owned()),
            body: None,
            tags: vec!["show"],
            author: "css_enjoyer".to_owned(),
            score: 9,
            created_at: hours(48),
        });
        board.push_item(Item {
            id: 0,
            title: "shadcn/ui: build your component library".to_owned(),
            url: Some("https://ui.shadcn.com".to_owned()),
            body: None,
            tags: vec!["show"],
            author: "css_enjoyer".to_owned(),
            score: 6,
            created_at: hours(52),
        });

        board.push_comment(Comment {
            id: 0,
            item_id: show_id,
            parent_id: None,
            author: "lurker99".to_owned(),
            body: "The tag-pill filter working without JavaScript is a nice touch. Most demos skip the no-JS path entirely.".to_owned(),
            created_at: hours(1),
        });
        let reply_id = board.push_comment(Comment {
            id: 0,
            item_id: show_id,
            parent_id: None,
            author: "async_fan".to_owned(),
            body: "Doesn't the comment tree hit Rust's \"recursion in an async fn requires boxing\" error? `view!` needs async.".to_owned(),
            created_at: hours(1),
        });
        board.push_comment(Comment {
            id: 0,
            item_id: show_id,
            parent_id: Some(reply_id),
            author: "maintainer".to_owned(),
            body: "It would, so the recursive call is wrapped in `Box::pin(...).await` -- moves that one call onto the heap, which is enough to give the compiler a finite size again.".to_owned(),
            created_at: hours(1),
        });
        board.push_comment(Comment {
            id: 0,
            item_id: intro_id,
            parent_id: None,
            author: "skeptical_dev".to_owned(),
            body: "\"Early-stage and experimental\" right in the README is refreshingly honest. Curious how the `$()` vocabulary grows from here.".to_owned(),
            created_at: hours(6),
        });

        board
    }

    // recover from poisoning rather than unwrap: one panicking handler must not
    // wedge every later request
    fn items(&self) -> MutexGuard<'_, Vec<Item>> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn comments(&self) -> MutexGuard<'_, Vec<Comment>> {
        self.comments.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push_item(&self, mut item: Item) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        item.id = id;
        self.items().push(item);
        id
    }

    fn push_comment(&self, mut comment: Comment) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        comment.id = id;
        self.comments().push(comment);
        id
    }

    pub fn submit_item(&self, title: String, url: Option<String>, body: Option<String>, author: String) -> u64 {
        let tags = if url.is_none() { vec!["ask"] } else { Vec::new() };
        self.push_item(Item {
            id: 0,
            title,
            url,
            body,
            tags,
            author,
            score: 1,
            created_at: SystemTime::now(),
        })
    }

    pub fn submit_comment(&self, item_id: u64, parent_id: Option<u64>, author: String, body: String) -> Option<u64> {
        if !self.items().iter().any(|item| item.id == item_id) {
            return None;
        }
        Some(self.push_comment(Comment {
            id: 0,
            item_id,
            parent_id,
            author,
            body,
            created_at: SystemTime::now(),
        }))
    }

    pub fn upvote(&self, item_id: u64) -> Option<u32> {
        let mut items = self.items();
        let item = items.iter_mut().find(|item| item.id == item_id)?;
        item.score += 1;
        Some(item.score)
    }

    pub fn all_tags(&self) -> Vec<&'static str> {
        let mut tags: Vec<&'static str> = self.items().iter().flat_map(|item| item.tags.iter().copied()).collect();
        tags.sort_unstable();
        tags.dedup();
        tags
    }

    pub fn ranked_items(&self, tag: &str) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .items()
            .iter()
            .filter(|item| tag.is_empty() || item.tags.contains(&tag))
            .cloned()
            .collect();
        items.sort_unstable_by(|a, b| b.score.cmp(&a.score).then(b.created_at.cmp(&a.created_at)));
        items
    }

    pub fn get_item(&self, item_id: u64) -> Option<Item> {
        self.items().iter().find(|item| item.id == item_id).cloned()
    }

    pub fn comment_count(&self, item_id: u64) -> usize {
        self.comments().iter().filter(|comment| comment.item_id == item_id).count()
    }

    pub fn comments_for(&self, item_id: u64) -> Vec<Comment> {
        let mut comments: Vec<Comment> = self.comments().iter().filter(|comment| comment.item_id == item_id).cloned().collect();
        comments.sort_unstable_by_key(|comment| comment.created_at);
        comments
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn total_comment_count(&self) -> usize {
        self.comments().len()
    }
}

/// same author always maps to the same hue
pub fn avatar_color(author: &str) -> String {
    let hash = author.bytes().fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(u32::from(b)));
    format!("oklch(0.6 0.1 {})", hash % 360)
}

pub const MAX_TITLE: usize = 300;
pub const MAX_URL: usize = 2048;
pub const MAX_BODY: usize = 20_000;
pub const MAX_AUTHOR: usize = 60;

/// chars, not bytes, so limits mean the same in every alphabet
pub fn over_limit(value: &str, max: usize) -> bool {
    value.chars().count() > max
}

/// http/https only; anything else becomes an executable href
pub fn sanitize_url(input: &str) -> Option<String> {
    let url = input.trim();
    let (scheme, rest) = url.split_once("://")?;
    let is_web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    let has_host = rest.split(['/', '?', '#']).next().is_some_and(|host| !host.is_empty());
    (is_web && has_host).then(|| url.to_owned())
}

pub fn domain_of(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = without_scheme.split(['/', '?', '#']).next().unwrap_or(without_scheme);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

pub fn time_ago(at: SystemTime) -> String {
    let Ok(elapsed) = SystemTime::now().duration_since(at) else {
        return "just now".to_owned();
    };
    let secs = elapsed.as_secs();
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

pub async fn render_comments(cx: &Cx, comments: &[Comment], parent_id: Option<u64>, depth: u32) -> Result {
    let children: Vec<&Comment> = comments.iter().filter(|comment| comment.parent_id == parent_id).collect();

    let mut rendered: Vec<(&Comment, View)> = Vec::with_capacity(children.len());
    for comment in children {
        let subtree = Box::pin(render_comments(cx, comments, Some(comment.id), depth + 1)).await?;
        rendered.push((comment, subtree));
    }

    view! {
        cx =>
        for (comment, subtree) in rendered {
            <div class="mt-3 border-l border-border pl-3">
                <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
                    <span
                        class="inline-flex size-4 shrink-0 items-center justify-center rounded-full text-[9px] font-semibold text-white"
                        style=(format!("background: {}", avatar_color(&comment.author)))
                    >(comment.author.chars().next().unwrap_or('?').to_uppercase().to_string())</span>
                    (comment.author.clone()) " - " (time_ago(comment.created_at))
                </p>
                <div class="prose prose-sm mt-1 max-w-none text-sm">(Markdown(&comment.body))</div>
                (subtree)
            </div>
        }
    }
}
