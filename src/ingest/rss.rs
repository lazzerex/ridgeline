use std::time::Duration;

use feed_rs::model::Entry;
use time::OffsetDateTime;
use ureq::http::{Response, StatusCode};

use crate::{
    content::{MAX_TITLE, sanitize_url},
    repo::{articles::Incoming, sources::Source},
};

/// a feed description is a teaser, not the article; anything longer is the
/// publisher inlining the whole post
const MAX_SUMMARY: usize = 500;

/// feed tags are a hint, not a taxonomy, so only the first few are kept
const MAX_TAGS: usize = 5;

const USER_AGENT: &str = concat!(
    "ridgeline/",
    env!("CARGO_PKG_VERSION"),
    " (+https://ridgeline-news.onrender.com)"
);

type Error = Box<dyn std::error::Error + Send + Sync>;

pub enum Fetched {
    /// the server answered 304, so the stored validators still hold
    Unchanged,
    Feed {
        items: Vec<Incoming>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// a clone shares the connection pool, so every source reuses one agent
pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_global(Some(Duration::from_secs(20)))
        // 304 is the point of a conditional request, so a status cannot be an error
        .http_status_as_error(false)
        .build()
        .into()
}

/// blocking; the worker runs this on the blocking pool.
///
/// a 200 where a 304 was expected is normal: a cdn can serve one resource from
/// nodes whose validators differ, so the etag we send back may be another
/// node's. dedup absorbs the reply, which is why a miss only costs bandwidth
pub fn fetch(agent: &ureq::Agent, source: &Source) -> Result<Fetched, Error> {
    let mut request = agent.get(&source.rss_url);
    if let Some(etag) = &source.etag {
        request = request.header("If-None-Match", etag);
    }
    if let Some(since) = &source.last_modified {
        request = request.header("If-Modified-Since", since);
    }

    let response = request.call()?;
    let status = response.status();
    if status == StatusCode::NOT_MODIFIED {
        return Ok(Fetched::Unchanged);
    }
    if !status.is_success() {
        return Err(format!("{status} from {}", source.rss_url).into());
    }

    // headers first: reading the body consumes the response
    let etag = header(&response, "etag");
    let last_modified = header(&response, "last-modified");
    let body = response.into_body().read_to_vec()?;

    Ok(Fetched::Feed {
        items: parse(&body)?,
        etag,
        last_modified,
    })
}

/// separate from `fetch` so the shape of a feed can be tested without a network
pub fn parse(body: &[u8]) -> Result<Vec<Incoming>, Error> {
    let feed = feed_rs::parser::parse(body)?;
    Ok(feed.entries.into_iter().filter_map(incoming).collect())
}

fn header<B>(response: &Response<B>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// an entry with no title or no usable link is not an article
fn incoming(entry: Entry) -> Option<Incoming> {
    let title = truncate(entry.title?.content.trim(), MAX_TITLE);
    if title.is_empty() {
        return None;
    }

    // atom marks the article "alternate"; rss leaves rel off entirely
    let url = entry
        .links
        .iter()
        .find(|link| link.rel.as_deref().is_none_or(|rel| rel == "alternate"))
        .and_then(|link| sanitize_url(&link.href))?;

    let summary = entry
        .summary
        .map(|text| text.content)
        .or_else(|| entry.content.and_then(|content| content.body))
        .map(|raw| truncate(&strip_html(&raw), MAX_SUMMARY))
        .filter(|text| !text.is_empty());

    let mut tags: Vec<String> = Vec::new();
    for category in entry.categories {
        let tag = category.term.trim().to_lowercase();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
        if tags.len() == MAX_TAGS {
            break;
        }
    }

    // a feed with no dates still belongs on the board, dated when we saw it
    let published_at = entry
        .published
        .or(entry.updated)
        .and_then(|at| OffsetDateTime::from_unix_timestamp(at.timestamp()).ok())
        .unwrap_or_else(OffsetDateTime::now_utc);

    Some(Incoming {
        title,
        url,
        summary,
        tags,
        published_at,
    })
}

/// summaries arrive as html and are stored as text; the empty builder keeps
/// the words and drops every tag
fn strip_html(input: &str) -> String {
    let text = ammonia::Builder::empty().clean(input).to_string();
    unescape(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// the cleaner re-escapes what it keeps, so an ampersand would otherwise be
/// stored as `&amp;` and shown that way. `&amp;` unwinds last, or `&amp;lt;`
/// would decode twice
fn unescape(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

fn truncate(input: &str, max: usize) -> String {
    let mut out: String = input.chars().take(max).collect();
    if input.chars().count() > max {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{MAX_SUMMARY, parse, truncate, unescape};

    const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
    <title>Rust Blog</title>
    <entry>
        <title>Announcing rustup 1.29.1</title>
        <link rel="alternate" href="https://blog.rust-lang.org/2026/09/01/Rustup-1.29.1/"/>
        <id>https://blog.rust-lang.org/2026/09/01/Rustup-1.29.1/</id>
        <published>2026-09-01T00:00:00+00:00</published>
        <category term="Release"/>
        <category term="release"/>
        <content type="html">&lt;p&gt;A &lt;b&gt;patch&lt;/b&gt; release.&lt;/p&gt;&lt;script&gt;alert(1)&lt;/script&gt;</content>
    </entry>
    <entry>
        <title>No link here</title>
        <id>urn:uuid:1</id>
    </entry>
    <entry>
        <link rel="alternate" href="https://example.com/untitled"/>
        <id>urn:uuid:2</id>
    </entry>
    <entry>
        <title>Undated</title>
        <link rel="alternate" href="https://example.com/undated"/>
        <id>urn:uuid:3</id>
    </entry>
    <entry>
        <title>Not the web</title>
        <link rel="alternate" href="javascript:alert(1)"/>
        <id>urn:uuid:4</id>
    </entry>
</feed>"#;

    #[test]
    fn an_entry_becomes_an_article() {
        let items = parse(ATOM.as_bytes()).expect("parse");
        let first = &items[0];

        assert_eq!(first.title, "Announcing rustup 1.29.1");
        assert_eq!(
            first.url,
            "https://blog.rust-lang.org/2026/09/01/Rustup-1.29.1/"
        );
        assert_eq!(first.tags, ["release"], "tags are lowercased and deduped");
        assert_eq!(first.published_at.year(), 2026);
    }

    #[test]
    fn a_summary_is_stripped_of_its_markup() {
        let items = parse(ATOM.as_bytes()).expect("parse");
        let summary = items[0].summary.as_deref().expect("summary");

        assert_eq!(summary, "A patch release.");
        assert!(!summary.contains("alert(1)"), "{summary}");
    }

    #[test]
    fn entries_without_a_web_link_or_a_title_are_dropped() {
        let items = parse(ATOM.as_bytes()).expect("parse");
        let titles: Vec<&str> = items.iter().map(|item| item.title.as_str()).collect();

        assert_eq!(titles, ["Announcing rustup 1.29.1", "Undated"]);
    }

    #[test]
    fn an_undated_entry_is_dated_when_it_arrived() {
        let items = parse(ATOM.as_bytes()).expect("parse");
        let undated = items.iter().find(|item| item.title == "Undated").unwrap();
        let now = time::OffsetDateTime::now_utc();

        assert!((now - undated.published_at).whole_seconds().abs() < 60);
    }

    #[test]
    fn rss_entries_parse_as_well_as_atom() {
        let feed = r#"<?xml version="1.0"?>
<rss version="2.0"><channel><title>Example</title>
<item>
    <title>A link post</title>
    <link>https://example.com/post</link>
    <description>Plain &amp; simple.</description>
    <pubDate>Tue, 01 Sep 2026 09:00:00 GMT</pubDate>
</item>
</channel></rss>"#;

        let items = parse(feed.as_bytes()).expect("parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].url, "https://example.com/post");
        assert_eq!(items[0].summary.as_deref(), Some("Plain & simple."));
    }

    #[test]
    fn a_malformed_feed_is_an_error_not_a_panic() {
        assert!(parse(b"<rss><channel><item>").is_err());
        assert!(parse(b"not xml at all").is_err());
        assert!(parse(b"").is_err());
    }

    #[test]
    fn truncation_counts_characters_not_bytes() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abcdef", 3), "abc…");
        assert_eq!(truncate("héllo wörld", 4), "héll…");

        let long = "x".repeat(MAX_SUMMARY * 2);
        assert_eq!(
            truncate(&long, MAX_SUMMARY).chars().count(),
            MAX_SUMMARY + 1
        );
    }

    #[test]
    fn escapes_unwind_exactly_once() {
        assert_eq!(unescape("a &amp; b"), "a & b");
        assert_eq!(unescape("&lt;b&gt;"), "<b>");
        assert_eq!(
            unescape("&amp;lt;"),
            "&lt;",
            "an escaped entity must survive as text"
        );
    }
}

#[cfg(test)]
mod live {
    use super::{Fetched, agent, fetch};
    use crate::repo::sources::Source;

    #[test]
    #[ignore = "hits the network"]
    fn a_conditional_refetch_is_not_modified() {
        let agent = agent();
        let mut source = Source {
            id: 0,
            name: "Rust Blog".to_owned(),
            rss_url: "https://blog.rust-lang.org/feed.xml".to_owned(),
            etag: None,
            last_modified: None,
        };

        let Fetched::Feed {
            etag,
            last_modified,
            ..
        } = fetch(&agent, &source).expect("first fetch")
        else {
            panic!("a first fetch has no validators to send");
        };
        eprintln!("stored etag={etag:?} last_modified={last_modified:?}");

        source.etag = etag;
        source.last_modified = last_modified;
        match fetch(&agent, &source).expect("second fetch") {
            Fetched::Unchanged => eprintln!("second fetch: 304"),
            Fetched::Feed { etag, .. } => panic!("second fetch: 200, etag now {etag:?}"),
        }
    }
}
