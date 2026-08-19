use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    context::{Cx, app_context},
    icon::icon,
    router::{
        content::Form,
        error::{RouterErrorExt, SeeOther, see_other},
        page, path_param, query_params, route,
    },
    view::{attributes, class, view},
};

use crate::{
    app::{VOTE_BUTTON, VOTE_DOWN_TINT, VOTE_UP_TINT, vote_item},
    auth::current_user,
    components::{
        avatar::avatar,
        badge::{BadgeVariant, badge},
        button::button,
        label::label,
        textarea::textarea,
    },
    content::{MAX_BODY, Markdown, over_limit, render_comments, time_ago},
    repo::{articles, comments},
};

topcoat::icon::iconify::include!("feather");

// overrides the id module's segment, so this serves /items/{item_id}
path_param!(item_id: i64, error = not_found);

#[query_params]
struct ItemError {
    error: Option<String>,
    created: Option<String>,
}

#[page]
async fn item_detail(cx: &Cx) -> Result {
    let item_id = *path_param::<ItemId>(cx)?;
    let pool: &PgPool = app_context(cx);
    let viewer = current_user(cx).await?;
    let item = articles::get(pool, item_id, viewer.as_ref().map(|user| user.id))
        .await?
        .ok_or_not_found()?;
    let comments = comments::for_article(pool, item_id).await?;
    let comment_count = comments.len();
    let signed_in = viewer.is_some();
    let query = query_params::<ItemError>(cx).ok();
    let error = query.as_ref().and_then(|q| q.error.clone());
    let just_created = query.as_ref().is_some_and(|q| q.created.is_some());

    view! {
        signal item_id = item_id as f64 ;
        signal score = item.score ;
        signal my_vote = f64::from(item.my_vote);

        if just_created {
            <div class="mb-4 animate-fade-in-down rounded-lg border border-border bg-foreground/5 px-4 py-3 text-sm">
                "Submitted! Thanks for sharing."
            </div>
        }

        <article>
            <h1 class="text-2xl font-bold tracking-tight">(item.title.clone())</h1>
            <div class="mt-2 flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
                if signed_in {
                    <button
                        aria-label="Upvote"
                        :data-voted=$(if my_vote.get() > 0.0 { "true" } else { "false" })
                        class=(class!("inline-flex items-center gap-1", VOTE_BUTTON, VOTE_UP_TINT))
                        @click=$(async |_e| {
                            let next = if my_vote.get() > 0.0 { 0.0 } else { 1.0 };
                            score.set(vote_item(item_id.get(), 1.0).await);
                            my_vote.set(next);
                        })
                    >
                        icon(data: feather::CHEVRON_UP, size: 14)
                        $(score.get()) " points"
                    </button>
                    <button
                        aria-label="Downvote"
                        :data-voted=$(if my_vote.get() < 0.0 { "true" } else { "false" })
                        class=(class!("inline-flex items-center gap-1", VOTE_BUTTON, VOTE_DOWN_TINT))
                        @click=$(async |_e| {
                            let next = if my_vote.get() < 0.0 { 0.0 } else { -1.0 };
                            score.set(vote_item(item_id.get(), -1.0).await);
                            my_vote.set(next);
                        })
                    >
                        icon(data: feather::CHEVRON_DOWN, size: 14)
                    </button>
                } else {
                    <a href="/login" class=(class!("inline-flex items-center gap-1", VOTE_BUTTON))>
                        icon(data: feather::CHEVRON_UP, size: 14)
                        $(score.get()) " points"
                    </a>
                }
                <span class="flex items-center gap-1.5">
                    avatar(name: item.author.clone())
                    "by " (item.author.clone())
                </span>
                <span>(time_ago(item.published_at))</span>
                for tag in item.tags.clone() {
                    badge(variant: BadgeVariant::Outline, (tag))
                }
            </div>

            match item.url.clone() {
                Some(url) => <a href=(url.clone()) class="mt-4 block text-sm break-all underline underline-offset-2">(url)</a>,
                None => "",
            }
            match item.body.clone() {
                Some(body) => <div class="markdown mt-4">(Markdown(&body))</div>,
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
            match viewer {
                Some(_) => <form method="post" class="mt-4 flex flex-col gap-2">
                    label(attrs: attributes! { for="comment-body" }, "Comment")
                    textarea(attrs: attributes! { id="comment-body" name="body" required=(true) maxlength=(MAX_BODY.to_string()) placeholder="Markdown supported." })
                    <div>
                        button(attrs: attributes! { type="submit" }, "Post comment")
                    </div>
                </form>,
                None => <p class="mt-4 text-sm text-muted-foreground">
                    <a href="/login" class="underline underline-offset-2">"Sign in"</a>
                    " to join the discussion."
                </p>,
            }

            <div class="mt-6">
                (render_comments(cx, &comments, None).await?)
            </div>
        </section>
    }
}

#[derive(serde::Deserialize)]
struct NewComment {
    body: String,
}

#[route(POST)]
async fn add_comment(cx: &Cx, Form(form): Form<NewComment>) -> Result<SeeOther> {
    let item_id = *path_param::<ItemId>(cx)?;
    let Some(user) = current_user(cx).await? else {
        return Ok(see_other("/login"));
    };

    if form.body.trim().is_empty() {
        return Ok(see_other(&format!(
            "/items/{item_id}?error=empty_comment#comments"
        )));
    }
    if over_limit(&form.body, MAX_BODY) {
        return Ok(see_other(&format!(
            "/items/{item_id}?error=too_long#comments"
        )));
    }

    let pool: &PgPool = app_context(cx);
    comments::create(pool, item_id, user.id, None, form.body.trim()).await?;
    Ok(see_other(&format!("/items/{item_id}#comments")))
}
