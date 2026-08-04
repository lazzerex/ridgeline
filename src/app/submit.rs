use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page, query_params, route,
    },
    view::{attributes, view},
};

use crate::{
    board::{Board, MAX_AUTHOR, MAX_BODY, MAX_TITLE, MAX_URL, over_limit, sanitize_url},
    components::{button::button, input::input, label::label, textarea::textarea},
};

#[query_params]
struct SubmitError {
    error: Option<String>,
}

#[page]
async fn submit_form(cx: &Cx) -> Result {
    let error = query_params::<SubmitError>(cx).ok().and_then(|q| q.error.clone());

    view! {
        <h1 class="text-2xl font-bold tracking-tight">"Submit"</h1>
        <p class="mt-2 text-sm text-muted-foreground">
            "Share a link, or leave the URL blank to start a text discussion."
        </p>

        match error.as_deref() {
            Some("empty_title") => <p class="mt-2 text-sm text-destructive">"Title can't be empty."</p>,
            Some("invalid_url") => <p class="mt-2 text-sm text-destructive">"URL must start with http:// or https://."</p>,
            Some("too_long") => <p class="mt-2 text-sm text-destructive">"One of those fields is too long."</p>,
            _ => "",
        }

        <form method="post" class="mt-6 flex flex-col gap-3">
            label(attrs: attributes! { for="submit-title" }, "Title")
            input(attrs: attributes! { id="submit-title" name="title" required=(true) maxlength=(MAX_TITLE.to_string()) placeholder="What are you sharing?" })

            label(attrs: attributes! { for="submit-url" }, "URL (optional)")
            input(attrs: attributes! { id="submit-url" name="url" type="url" maxlength=(MAX_URL.to_string()) placeholder="https://..." })

            label(attrs: attributes! { for="submit-body" }, "Text (optional, Markdown supported)")
            textarea(attrs: attributes! { id="submit-body" name="body" maxlength=(MAX_BODY.to_string()) placeholder="Only used when there is no URL." })

            label(attrs: attributes! { for="submit-author" }, "Name")
            input(attrs: attributes! { id="submit-author" name="author" maxlength=(MAX_AUTHOR.to_string()) placeholder="Anonymous" })

            <div>
                button(attrs: attributes! { type="submit" }, "Submit")
            </div>
        </form>
    }
}

#[derive(serde::Deserialize)]
struct NewItem {
    title: String,
    url: Option<String>,
    body: Option<String>,
    author: String,
}

#[route(POST)]
async fn create_item(cx: &Cx, Form(form): Form<NewItem>) -> Result<SeeOther> {
    if form.title.trim().is_empty() {
        return Ok(see_other("/submit?error=empty_title"));
    }

    let too_long = over_limit(&form.title, MAX_TITLE)
        || over_limit(&form.author, MAX_AUTHOR)
        || form.url.as_deref().is_some_and(|url| over_limit(url, MAX_URL))
        || form.body.as_deref().is_some_and(|body| over_limit(body, MAX_BODY));
    if too_long {
        return Ok(see_other("/submit?error=too_long"));
    }

    let submitted_url = form.url.filter(|value| !value.trim().is_empty());
    let url = match submitted_url.as_deref().map(sanitize_url) {
        Some(None) => return Ok(see_other("/submit?error=invalid_url")),
        parsed => parsed.flatten(),
    };

    let board: &Board = app_context(cx);
    let body = form.body.filter(|value| !value.trim().is_empty());
    let author = if form.author.trim().is_empty() { "Anonymous".to_owned() } else { form.author };
    let id = board.submit_item(form.title, url, body, author);
    Ok(see_other(&format!("/items/{id}?created=1")))
}
