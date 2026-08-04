use topcoat::{
    Result,
    context::{Cx, app_context},
    icon::icon,
    router::{
        content::Form,
        error::{RouterErrorExt, SeeOther, see_other},
        page, path_param, query_params, route,
    },
    view::{attributes, view},
};

use crate::{
    app::{has_voted, upvote_item},
    board::{
        Board, MAX_AUTHOR, MAX_BODY, Markdown, avatar_color, over_limit, render_comments, time_ago,
    },
    components::{
        badge::{BadgeVariant, badge},
        button::button,
        input::input,
        label::label,
        textarea::textarea,
    },
};

topcoat::icon::iconify::include!("feather");

// overrides the id module's segment, so this serves /items/{item_id}
path_param!(item_id: u64, error = not_found);

#[query_params]
struct ItemError {
    error: Option<String>,
    created: Option<String>,
}

#[page]
async fn item_detail(cx: &Cx) -> Result {
    let item_id = *path_param::<ItemId>(cx)?;
    let board: &Board = app_context(cx);
    let item = board.get_item(item_id).ok_or_not_found()?;
    let comments = board.comments_for(item_id);
    let comment_count = comments.len();
    let already_voted = has_voted(cx, item_id);
    let query = query_params::<ItemError>(cx).ok();
    let error = query.as_ref().and_then(|q| q.error.clone());
    let just_created = query.as_ref().is_some_and(|q| q.created.is_some());

    view! {
        signal item_id = item_id as f64 ;
        signal score = f64::from(item.score) ;
        signal voted = already_voted;

        if just_created {
            <div class="mb-4 animate-fade-in-down rounded-lg border border-border bg-foreground/5 px-4 py-3 text-sm">
                "Submitted! Thanks for sharing."
            </div>
        }

        <article>
            <h1 class="text-2xl font-bold tracking-tight">(item.title.clone())</h1>
            <div class="mt-2 flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
                <button
                    aria-label="Upvote"
                    :disabled=$(voted.get())
                    :class=$(if voted.get() {
                        "inline-flex items-center gap-1 enabled:hover:text-foreground disabled:opacity-40 transition-all active:scale-[0.97] text-primary animate-vote-pop"
                    } else {
                        "inline-flex items-center gap-1 enabled:hover:text-foreground disabled:opacity-40 transition-all active:scale-[0.97]"
                    })
                    @click=$(async |_e| {
                        score.set(upvote_item(item_id.get()).await);
                        voted.set(true);
                    })
                >
                    icon(data: feather::CHEVRON_UP, size: 14)
                    $(score.get()) " points"
                </button>
                <span class="flex items-center gap-1.5">
                    <span
                        class="inline-flex size-4 shrink-0 items-center justify-center rounded-full text-[9px] font-semibold text-white"
                        style=(format!("background: {}", avatar_color(&item.author)))
                    >(item.author.chars().next().unwrap_or('?').to_uppercase().to_string())</span>
                    "by " (item.author.clone())
                </span>
                <span>(time_ago(item.created_at))</span>
                for tag in item.tags.clone() {
                    badge(variant: BadgeVariant::Outline, (tag))
                }
            </div>

            match item.url.clone() {
                Some(url) => <a href=(url.clone()) class="mt-4 block text-sm break-all underline underline-offset-2">(url)</a>,
                None => "",
            }
            match item.body.clone() {
                Some(body) => <div class="prose prose-sm mt-4 max-w-none">(Markdown(&body))</div>,
                None => "",
            }
        </article>

        <section class="mt-10" id="comments">
            <h2 class="text-lg font-semibold">(comment_count.to_string()) " comments"</h2>

            match error.as_deref() {
                Some("empty_comment") => <p class="mt-2 text-sm text-destructive">"Comment can't be empty."</p>,
                Some("too_long") => <p class="mt-2 text-sm text-destructive">"That comment is too long."</p>,
                _ => "",
            }

            // posts top-level only; the renderer handles arbitrary nesting
            <form method="post" class="mt-4 flex flex-col gap-2">
                label(attrs: attributes! { for="comment-author" }, "Name")
                input(attrs: attributes! { id="comment-author" name="author" maxlength=(MAX_AUTHOR.to_string()) placeholder="Anonymous" })
                label(attrs: attributes! { for="comment-body" }, "Comment")
                textarea(attrs: attributes! { id="comment-body" name="body" required=(true) maxlength=(MAX_BODY.to_string()) placeholder="Markdown supported." })
                <div>
                    button(attrs: attributes! { type="submit" }, "Post comment")
                </div>
            </form>

            <div class="mt-6">
                (render_comments(cx, &comments, None, 0).await?)
            </div>
        </section>
    }
}

#[derive(serde::Deserialize)]
struct NewComment {
    author: String,
    body: String,
}

#[route(POST)]
async fn add_comment(cx: &Cx, Form(form): Form<NewComment>) -> Result<SeeOther> {
    let item_id = *path_param::<ItemId>(cx)?;

    if form.body.trim().is_empty() {
        return Ok(see_other(&format!("/items/{item_id}?error=empty_comment#comments")));
    }
    if over_limit(&form.body, MAX_BODY) || over_limit(&form.author, MAX_AUTHOR) {
        return Ok(see_other(&format!("/items/{item_id}?error=too_long#comments")));
    }

    let board: &Board = app_context(cx);
    let author = if form.author.trim().is_empty() { "Anonymous".to_owned() } else { form.author };
    board.submit_comment(item_id, None, author, form.body);
    Ok(see_other(&format!("/items/{item_id}#comments")))
}
