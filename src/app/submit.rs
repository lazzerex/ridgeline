use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{Form, SeeOther, page, query_params, route, see_other},
    view::{attributes, view},
};

use crate::{
    board::Board,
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
            _ => "",
        }

        <form method="post" class="mt-6 flex flex-col gap-3">
            label(attrs: attributes! { for="submit-title" }, "Title")
            input(attrs: attributes! { id="submit-title" name="title" required=(true) placeholder="What are you sharing?" })

            label(attrs: attributes! { for="submit-url" }, "URL (optional)")
            input(attrs: attributes! { id="submit-url" name="url" type="url" placeholder="https://..." })

            label(attrs: attributes! { for="submit-body" }, "Text (optional, Markdown supported)")
            textarea(attrs: attributes! { id="submit-body" name="body" placeholder="Only used when there is no URL." })

            label(attrs: attributes! { for="submit-author" }, "Name")
            input(attrs: attributes! { id="submit-author" name="author" placeholder="Anonymous" })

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

    let board: &Board = app_context(cx);
    let url = form.url.filter(|value| !value.trim().is_empty());
    let body = form.body.filter(|value| !value.trim().is_empty());
    let author = if form.author.trim().is_empty() { "Anonymous".to_owned() } else { form.author };
    let id = board.submit_item(form.title, url, body, author);
    Ok(see_other(&format!("/items/{id}?created=1")))
}
