use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    context::{Cx, context},
    router::{
        content::Form,
        error::{RouterErrorExt, SeeOther, see_other},
        page, query_params, route,
    },
    view::{View, attributes, view},
};

use crate::{
    auth::current_user,
    components::{button::button, input::input, label::label, textarea::textarea},
    content::{MAX_BODY, MAX_TITLE, MAX_URL, over_limit, sanitize_url},
    repo::articles,
};

#[query_params]
struct SubmitError {
    error: Option<String>,
}

#[page]
async fn submit_form(cx: &Cx) -> Result<impl View> {
    current_user(cx).await?.ok_or_redirect("/login")?;
    let error = query_params::<SubmitError>(cx)
        .ok()
        .and_then(|q| q.error.clone());

    Ok(view! {
        <h1 class="text-2xl font-bold tracking-tight">"Submit"</h1>
        <p class="mt-2 text-sm text-muted-foreground">
            "Share a link, or leave the URL blank to start a text discussion."
        </p>

        match error.as_deref() {
            Some("empty_title") => <p class="mt-2 text-sm text-destructive">"Title can't be empty."</p>,
            Some("invalid_url") => <p class="mt-2 text-sm text-destructive">"URL must start with http:// or https://."</p>,
            Some("too_long") => <p class="mt-2 text-sm text-destructive">"One of those fields is too long."</p>,
            Some("empty_body") => <p class="mt-2 text-sm text-destructive">"Add a URL or some text."</p>,
            _ => "",
        }

        <form method="post" class="mt-6 flex flex-col gap-3">
            label(attrs: attributes! { for="submit-title" }, "Title")
            input(attrs: attributes! { id="submit-title" name="title" required=(true) maxlength=(MAX_TITLE.to_string()) placeholder="What are you sharing?" })

            label(attrs: attributes! { for="submit-url" }, "URL (optional)")
            input(attrs: attributes! { id="submit-url" name="url" type="url" maxlength=(MAX_URL.to_string()) placeholder="https://..." })

            label(attrs: attributes! { for="submit-body" }, "Text (optional, Markdown supported)")
            textarea(attrs: attributes! { id="submit-body" name="body" maxlength=(MAX_BODY.to_string()) placeholder="Only used when there is no URL." })

            <div>
                button(attrs: attributes! { type="submit" }, "Submit")
            </div>
        </form>
    })
}

#[derive(serde::Deserialize)]
struct NewItem {
    title: String,
    url: Option<String>,
    body: Option<String>,
}

#[route(POST)]
async fn create_item(cx: &Cx, Form(form): Form<NewItem>) -> Result<SeeOther> {
    let Some(user) = current_user(cx).await? else {
        return Ok(see_other("/login"));
    };

    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other("/submit?error=empty_title"));
    }

    let too_long = over_limit(title, MAX_TITLE)
        || form
            .url
            .as_deref()
            .is_some_and(|url| over_limit(url, MAX_URL))
        || form
            .body
            .as_deref()
            .is_some_and(|body| over_limit(body, MAX_BODY));
    if too_long {
        return Ok(see_other("/submit?error=too_long"));
    }

    let submitted_url = form.url.filter(|value| !value.trim().is_empty());
    let url = match submitted_url.as_deref().map(sanitize_url) {
        Some(None) => return Ok(see_other("/submit?error=invalid_url")),
        parsed => parsed.flatten(),
    };

    let body = form.body.filter(|value| !value.trim().is_empty());
    if url.is_none() && body.is_none() {
        return Ok(see_other("/submit?error=empty_body"));
    }

    let pool: &PgPool = context(cx);
    let id = articles::create(pool, title, url.as_deref(), body.as_deref(), user.id).await?;
    Ok(see_other(format!("/items/{id}?created=1")))
}
