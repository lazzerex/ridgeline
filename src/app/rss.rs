use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{Body, IntoResponse, Response, header, headers, route},
};

use crate::board::Board;

struct Rss(String);

impl IntoResponse for Rss {
    fn into_response(self, _cx: &Cx) -> Result<Response> {
        Ok(Response::builder()
            .header("Content-Type", "application/rss+xml; charset=utf-8")
            .body(Body::from(self.0))?)
    }
}

// `rss.rs` would derive `/rss` from the module tree; the explicit path here
// overrides that to serve the conventional `/rss.xml`.
#[route(GET "/rss.xml")]
async fn feed(cx: &Cx) -> Result<Rss> {
    let board: &Board = app_context(cx);
    let base = headers(cx)
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map_or_else(|| "http://localhost:3000".to_owned(), |host| format!("http://{host}"));

    let mut items_xml = String::new();
    for item in board.ranked_items("").into_iter().take(20) {
        let link = item.url.clone().unwrap_or_else(|| format!("{base}/items/{}", item.id));
        let guid = format!("{base}/items/{}", item.id);
        items_xml.push_str(&format!(
            "<item><title>{}</title><link>{}</link><guid isPermaLink=\"false\">{}</guid><description>{}</description></item>",
            escape_xml(&item.title),
            escape_xml(&link),
            escape_xml(&guid),
            escape_xml(item.body.as_deref().unwrap_or_default()),
        ));
    }

    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><rss version=\"2.0\"><channel>\
         <title>Ridgeline</title><link>{base}/</link>\
         <description>Ridgeline: links and discussion about Topcoat and the Rust web ecosystem.</description>\
         {items_xml}</channel></rss>"
    );

    Ok(Rss(xml))
}

// Item titles and bodies come from user submissions; escape them before
// they land in the feed so a submitted `<` or `&` can't produce malformed
// or spoofed markup for feed readers.
fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
