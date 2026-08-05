use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{
        Body, header,
        request::headers,
        response::{IntoResponse, Response},
        route,
    },
};

use sqlx::postgres::PgPool;

use crate::repo::articles;

struct Rss(String);

impl IntoResponse for Rss {
    fn into_response(self, _cx: &Cx) -> Result<Response> {
        Ok(Response::builder()
            .header("Content-Type", "application/rss+xml; charset=utf-8")
            .body(Body::from(self.0))?)
    }
}

// explicit path overrides the /rss the module tree would derive
#[route(GET "/rss.xml")]
async fn feed(cx: &Cx) -> Result<Rss> {
    let pool: &PgPool = app_context(cx);
    let base = headers(cx)
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map_or_else(|| "http://localhost:3000".to_owned(), |host| format!("http://{host}"));

    let mut items_xml = String::new();
    for item in articles::list(pool, None, None).await?.into_iter().take(20) {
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

// titles and bodies are user-submitted, so they cannot reach the feed unescaped
fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
