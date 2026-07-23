use std::{
    sync::{
        Mutex,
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
    /// `None` for a self-post: the discussion body lives in `body` instead.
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

/// In-memory item and comment store, held for the process lifetime as
/// `app_context`. Resets on restart; no database by design.
pub struct Board {
    items: Mutex<Vec<Item>>,
    comments: Mutex<Vec<Comment>>,
    next_id: AtomicU64,
    /// Identifies this process instance, so a `votes` cookie from a
    /// previous run (whose scores no longer exist) can be told apart from
    /// one from the current run.
    epoch: u64,
}

impl Board {
    pub fn seeded() -> Self {
        let board = Self {
            items: Mutex::new(Vec::new()),
            comments: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            epoch: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs(),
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

    fn push_item(&self, mut item: Item) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        item.id = id;
        self.items.lock().unwrap().push(item);
        id
    }

    fn push_comment(&self, mut comment: Comment) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        comment.id = id;
        self.comments.lock().unwrap().push(comment);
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
        if !self.items.lock().unwrap().iter().any(|item| item.id == item_id) {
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
        let mut items = self.items.lock().unwrap();
        let item = items.iter_mut().find(|item| item.id == item_id)?;
        item.score += 1;
        Some(item.score)
    }

    pub fn all_tags(&self) -> Vec<&'static str> {
        let mut tags: Vec<&'static str> = self.items.lock().unwrap().iter().flat_map(|item| item.tags.iter().copied()).collect();
        tags.sort_unstable();
        tags.dedup();
        tags
    }

    /// Ranked, optionally tag-filtered snapshot of the front page.
    pub fn ranked_items(&self, tag: &str) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|item| tag.is_empty() || item.tags.contains(&tag))
            .cloned()
            .collect();
        items.sort_unstable_by(|a, b| b.score.cmp(&a.score).then(b.created_at.cmp(&a.created_at)));
        items
    }

    pub fn get_item(&self, item_id: u64) -> Option<Item> {
        self.items.lock().unwrap().iter().find(|item| item.id == item_id).cloned()
    }

    pub fn comment_count(&self, item_id: u64) -> usize {
        self.comments.lock().unwrap().iter().filter(|comment| comment.item_id == item_id).count()
    }

    pub fn comments_for(&self, item_id: u64) -> Vec<Comment> {
        let mut comments: Vec<Comment> = self.comments.lock().unwrap().iter().filter(|comment| comment.item_id == item_id).cloned().collect();
        comments.sort_unstable_by_key(|comment| comment.created_at);
        comments
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn total_comment_count(&self) -> usize {
        self.comments.lock().unwrap().len()
    }
}

/// A deterministic, muted accent color for an author's avatar initial:
/// same name always maps to the same hue, so a given author reads as the
/// same color everywhere on the site.
pub fn avatar_color(author: &str) -> String {
    let hash = author.bytes().fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(u32::from(b)));
    format!("oklch(0.6 0.1 {})", hash % 360)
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

/// Markdown source rendered to trusted, unescaped HTML.
pub struct Markdown<'a>(pub &'a str);

impl NodeViewParts for Markdown<'_> {
    fn into_view_parts(self, _cx: &Cx, parts: &mut PartsWriter<'_>) {
        let options = pulldown_cmark::Options::ENABLE_TABLES
            | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
            | pulldown_cmark::Options::ENABLE_FOOTNOTES;
        let parser = pulldown_cmark::Parser::new_ext(self.0, options);

        let mut html = String::new();
        pulldown_cmark::html::push_html(&mut html, parser);

        // Rendered as Markdown, not raw HTML: no injection surface here.
        parts.push_str_unescaped(html);
    }
}

/// Renders a comment (sub)tree under `parent_id`. Not a `#[component]`, just
/// a plain `async fn`: `view!` needs an async context, but Rust rejects
/// unboxed recursion in `async fn`, so the recursive call is `Box::pin`'d.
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
