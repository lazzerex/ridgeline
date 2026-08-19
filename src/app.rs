mod about;
mod api;
mod items;
mod login;
mod logout;
mod register;
mod rss;
mod submit;

use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::{Cx, CxBuilder, app_context, memoize},
    cookie::{Cookie, Cookies, SameSite, cookies, time::Duration},
    font::fontsource::fontsource_font,
    icon::icon,
    router::{
        Body, Method, Next, StatusCode,
        error::{NotFoundError, too_many_requests, unauthorized},
        layer, layout, not_found, page, query_params,
        request::{headers, method, uri},
        response::Response,
    },
    runtime::{Event, procedure, shard},
    view::{attributes, class, view},
};

use crate::{
    auth::current_user,
    content::{domain_of, time_ago},
    rate_limit::{RateLimiter, client_key},
    repo::{
        articles::{self, Cursor},
        votes,
    },
    components::{
        avatar::avatar,
        button::{ButtonSize, ButtonVariant, button_variants},
        input::input,
        label::label,
    },
};

topcoat::icon::iconify::include!("feather");

// module_router misses procedures, shards and explicit-path routes; main adds .discover()
pub fn router() -> topcoat::router::RouterBuilder {
    topcoat::router::module_router!()
}

// without a catch-all, unmatched urls skip root_layout
not_found!("/");

const FAVICON: Asset = asset!("./assets/favicon.svg");

// voted state rides a data attribute so the class list can stay static
pub(crate) const VOTE_BUTTON: &str = "text-muted-foreground hover:text-foreground \
    active:scale-[0.97] transition-[color,background-color,transform] duration-150 \
    data-[voted=true]:animate-vote-pop";
pub(crate) const VOTE_UP_TINT: &str = "data-[voted=true]:text-primary";
pub(crate) const VOTE_DOWN_TINT: &str = "data-[voted=true]:text-destructive";

/// CookieStore::commit writes with no Path, so a cookie set in a procedure
/// would scope itself to /_topcoat/procedures/... and never come back
fn jar(cx: &Cx) -> impl Cookies {
    cookies(cx)
        .default_path("/")
        .default_http_only(true)
        .default_same_site(SameSite::Lax)
}

#[memoize]
fn theme(cx: &Cx) -> &'static str {
    match jar(cx).get("theme") {
        Some(cookie) if cookie.value() == "dark" => "dark",
        _ => "light",
    }
}

#[procedure]
async fn toggle_theme(cx: &Cx) -> Result<String> {
    let next = if *theme(cx) == "dark" { "light" } else { "dark" };
    jar(cx).add(
        Cookie::build(("theme", next))
            .path("/")
            .max_age(Duration::days(365))
            .build(),
    );
    Ok(next.to_owned())
}

// one layer, because discovered layers must have unique paths and this is the root
#[layer]
async fn request_layer(cx: &mut CxBuilder, body: Body, next: Next<'_>) -> Result<Response> {
    let start = std::time::Instant::now();

    if !matches!(*method(cx), Method::GET | Method::HEAD | Method::OPTIONS) {
        let limiter: &RateLimiter = app_context(cx);
        let forwarded = headers(cx)
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok());
        if let Err(retry_after) = limiter.check(client_key(forwarded)) {
            return Err(too_many_requests(retry_after).into());
        }
    }

    let response = next.run(cx, body).await?;
    println!("{} in {:?}", response.status(), start.elapsed());
    Ok(response)
}

#[layout]
async fn root_layout(cx: &Cx, slot: Result) -> Result {
    let path = uri(cx).path();
    let dark = *theme(cx) == "dark";
    let reading = path.starts_with("/items/");
    let viewer = current_user(cx).await?;

    let content = match slot {
        Err(error) if error.downcast_ref::<NotFoundError>().is_some() => view! {
            (StatusCode::NOT_FOUND)
            <div class="py-24 text-center">
                <h1 class="text-2xl font-bold tracking-tight">"404"</h1>
                <p class="mt-2 text-muted-foreground">"That page doesn't exist."</p>
                <a href="/" class="mt-4 inline-block underline underline-offset-2">"Back to the board"</a>
            </div>
        },
        content => content,
    }?;

    view! {
        <!DOCTYPE html>

        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"Ridgeline"</title>
                <meta
                    name="description"
                    content="Ridgeline: a link and discussion board built with Topcoat, Tokio's server-rendered Rust framework."
                >
                <link rel="icon" type="image/svg+xml" href=(FAVICON)>
                <link rel="alternate" type="application/rss+xml" title="Ridgeline" href="/rss.xml">
                topcoat::font::link(font: fontsource_font!(GEIST))
                <link rel="stylesheet" href=(topcoat::tailwind::stylesheet!())>
                topcoat::dev::script()
                topcoat::runtime::script()
            </head>
            <body>
                // runtime only hydrates inside body; a signal declared outside it kills the whole page
                signal dark_signal = dark ;
                signal progress = 0.0;

                <div :class=$(if dark_signal.get() { "dark" } else { "" })>
                <div
                    class="flex min-h-screen flex-col bg-background font-sans text-foreground antialiased transition-colors duration-300"
                    if reading {
                        @scroll=$(|_e: Event| {
                            progress.set(raw!(
                                "(document.documentElement.scrollTop / (document.documentElement.scrollHeight - document.documentElement.clientHeight || 1)) * 100",
                                0.0
                            ));
                        })
                    }
                >
                    if reading {
                        <div
                            class="fixed inset-x-0 top-0 z-50 h-1 origin-left bg-primary"
                            :style=$({
                                let p = progress.get() / 100.0;
                                raw!("`transform: scaleX(${p})`", format!("transform: scaleX({p})"))
                            })
                        ></div>
                    }
                    <header class="border-b border-border transition-colors duration-300">
                        <div class="mx-auto flex max-w-2xl flex-wrap items-center justify-between gap-y-2 px-4 py-4">
                            <a href="/" class="text-base font-semibold tracking-tight sm:text-lg">"Ridgeline"</a>
                            <nav class="flex items-center gap-3 text-sm sm:gap-4">
                                <a href="/" class=(class!("transition-colors hover:text-foreground", "text-foreground font-medium" if path == "/" else "text-muted-foreground"))>
                                    "Home"
                                </a>
                                <a href="/submit" class=(class!("transition-colors hover:text-foreground", "text-foreground font-medium" if path == "/submit" else "text-muted-foreground"))>
                                    "Submit"
                                </a>
                                <a href="/about" class=(class!("transition-colors hover:text-foreground", "text-foreground font-medium" if path == "/about" else "text-muted-foreground"))>
                                    "About"
                                </a>
                                match viewer {
                                    Some(user) => <span class="flex items-center gap-3 sm:gap-4">
                                        <span class="text-foreground">(user.username.clone())</span>
                                        <form method="post" action="/logout">
                                            <button type="submit" class="text-muted-foreground transition-colors hover:text-foreground">
                                                "Sign out"
                                            </button>
                                        </form>
                                    </span>,
                                    None => <a
                                        href="/login"
                                        class=(class!("transition-colors hover:text-foreground", "text-foreground font-medium" if path == "/login" else "text-muted-foreground"))
                                    >"Sign in"</a>,
                                }
                                <a href="/rss.xml" class="hidden text-muted-foreground transition-colors hover:text-foreground sm:inline-flex" aria-label="RSS feed">
                                    icon(data: feather::RSS, size: 16)
                                </a>
                                <a
                                    href="https://github.com/tokio-rs/topcoat"
                                    class="hidden text-muted-foreground transition-colors hover:text-foreground sm:inline-flex"
                                    aria-label="Topcoat on GitHub"
                                >
                                    icon(data: feather::GITHUB, size: 16)
                                </a>
                                <button
                                    type="button"
                                    class=(button_variants(ButtonVariant::Ghost, ButtonSize::Icon))
                                    aria-label="Toggle color theme"
                                    @click=$(async |_e: Event| {
                                        let next = toggle_theme().await;
                                        dark_signal.set(next == "dark");
                                    })
                                >
                                    <span :hidden=$(dark_signal.get())>icon(data: feather::MOON, size: 16)</span>
                                    <span :hidden=$(!dark_signal.get())>icon(data: feather::SUN, size: 16)</span>
                                </button>
                            </nav>
                        </div>
                    </header>
                    <main class="mx-auto w-full max-w-2xl flex-1 px-4 py-8">
                        (content)
                    </main>
                    <footer class="border-t border-border py-4 text-center text-xs text-muted-foreground transition-colors duration-300">
                        "Built with " <a href="https://github.com/tokio-rs/topcoat" class="underline underline-offset-2 transition-colors hover:text-foreground">"Topcoat"</a> ". Source: " <a href="https://github.com/tokio-rs/topcoat" class="underline underline-offset-2 transition-colors hover:text-foreground">"tokio-rs/topcoat"</a> "."
                    </footer>
                </div>
                </div>
            </body>
        </html>
    }
}

#[query_params(error = redirect("?"))]
struct BoardQuery {
    tag: Option<String>,
    after: Option<String>,
}

/// one screen of the ranked list. the front page is unbounded without it, and
/// it grows with every submission
const PAGE: i64 = 30;

#[page]
async fn home(cx: &Cx) -> Result {
    let query = query_params::<BoardQuery>(cx)?;
    let active_tag = query.tag.clone().unwrap_or_default();
    let after = query.after.clone().unwrap_or_default();
    let pool: &PgPool = app_context(cx);
    let tags = articles::tags(pool).await?;
    let (total_items, total_comments) = articles::totals(pool).await?;

    view! {
        // two signals: the box shows every keystroke, the shard only sees the
        // text the visitor stopped on
        signal typed = String::new();
        signal search = String::new();

        <p class="mb-1 text-sm text-muted-foreground">
            "Links and discussion about Topcoat and the Rust web ecosystem, ranked by score."
        </p>
        <p class="mb-4 text-xs text-muted-foreground">
            (total_items.to_string()) " links - " (total_comments.to_string()) " comments"
        </p>

        <div class="mb-4 flex flex-wrap items-center gap-2 text-sm">
            <a
                href="/"
                class=(class!(
                    "rounded-full border border-border px-3 py-1 transition-colors",
                    "bg-foreground text-background" if active_tag.is_empty() else "text-muted-foreground hover:text-foreground"
                ))
            >
                "all"
            </a>
            for tag in tags {
                <a
                    href=(format!("/?tag={tag}"))
                    class=(class!(
                        "rounded-full border border-border px-3 py-1 transition-colors",
                        "bg-foreground text-background" if active_tag == tag else "text-muted-foreground hover:text-foreground"
                    ))
                >
                    (tag)
                </a>
            }
        </div>

        <div class="mb-6">
            label(attrs: attributes! { for="item-search" }, "Search")
            <div class="mt-1">
                input(
                    attrs: attributes! {
                        id="item-search"
                        type="search"
                        placeholder="rust, tailwind, dogfooding..."
                        :value=$(typed.get())
                        // the vocabulary has no timers, so the debounce is a
                        // raw timeout that publishes the settled text
                        @input=$(|e: Event| {
                            let _debounce = raw!(
                                "(clearTimeout(globalThis.__ridgelineSearch), \
                                  globalThis.__ridgelineSearch = setTimeout( \
                                      () => ${search}.set(${typed}.get()), 250), 0)",
                                0.0
                            );
                            typed.set(e.target.value)
                        })
                    }
                )
            </div>
        </div>

        front_page_items(query: $(search.get()), tag: $(active_tag.clone()), after: $(after.clone()))
    }
}

#[shard]
async fn front_page_items(cx: &Cx, query: String, tag: String, after: String) -> Result {
    let pool: &PgPool = app_context(cx);
    let needle = query.trim();
    let viewer = current_user(cx).await?;
    // a cursor names a position in the ranked list, which a search reorders, so
    // typing in the box starts again from the top rather than mid-way down
    let cursor = needle.is_empty().then(|| Cursor::parse(&after)).flatten();
    let filter = (!tag.is_empty()).then_some(tag.as_str());
    let viewer_id = viewer.as_ref().map(|user| user.id);

    // search is ranked by relevance and bounded to one page: a cursor names a
    // position in the ranked list, which relevance reorders
    let (items, resume_at) = if needle.is_empty() {
        let mut rows = articles::list(pool, filter, viewer_id, cursor, PAGE + 1).await?;

        // one row past the page tells us whether there is another page, without
        // a second count query over a growing table
        let overflowed = i64::try_from(rows.len()).unwrap_or(i64::MAX) > PAGE;
        if overflowed {
            rows.truncate(usize::try_from(PAGE).unwrap_or(usize::MAX));
        }
        let resume_at = overflowed
            .then(|| rows.last())
            .flatten()
            .map(articles::Article::cursor);
        (rows, resume_at)
    } else {
        (articles::search(pool, filter, needle, viewer_id, PAGE).await?, None)
    };

    let next = resume_at.map(|cursor| match tag.is_empty() {
        true => format!("/?after={cursor}"),
        false => format!("/?tag={tag}&after={cursor}"),
    });
    let signed_in = viewer.is_some();

    view! {
        if items.is_empty() {
            <p class="text-sm text-muted-foreground">"No items match that search."</p>
        }
        <ol class="flex flex-col">
            for (index, item) in items.into_iter().enumerate() {
                let comment_count = item.comment_count;
                let target = item.url.clone().unwrap_or_else(|| format!("/items/{}", item.id));
                let delay_ms = index.min(8) * 40;

                signal item_id = item.id as f64 ;
                signal score = item.score ;
                signal my_vote = f64::from(item.my_vote);

                <li
                    class="flex gap-3 border-b border-border py-3 last:border-b-0 animate-fade-in-up"
                    style=(format!("animation-delay: {delay_ms}ms"))
                >
                    <div class="flex w-6 shrink-0 flex-col items-center pt-0.5">
                        if signed_in {
                            <button
                                aria-label="Upvote"
                                :data-voted=$(if my_vote.get() > 0.0 { "true" } else { "false" })
                                class=(class!(VOTE_BUTTON, VOTE_UP_TINT))
                                @click=$(async |_e| {
                                    let next = if my_vote.get() > 0.0 { 0.0 } else { 1.0 };
                                    score.set(vote_item(item_id.get(), 1.0).await);
                                    my_vote.set(next);
                                })
                            >
                                icon(data: feather::CHEVRON_UP, size: 16)
                            </button>
                            <span class="text-xs tabular-nums text-muted-foreground">$(score.get())</span>
                            <button
                                aria-label="Downvote"
                                :data-voted=$(if my_vote.get() < 0.0 { "true" } else { "false" })
                                class=(class!(VOTE_BUTTON, VOTE_DOWN_TINT))
                                @click=$(async |_e| {
                                    let next = if my_vote.get() < 0.0 { 0.0 } else { -1.0 };
                                    score.set(vote_item(item_id.get(), -1.0).await);
                                    my_vote.set(next);
                                })
                            >
                                icon(data: feather::CHEVRON_DOWN, size: 16)
                            </button>
                        } else {
                            // anonymous visitors get a link, not a control that
                            // calls a procedure only to be turned away
                            <a href="/login" aria-label="Sign in to vote" class=(VOTE_BUTTON)>
                                icon(data: feather::CHEVRON_UP, size: 16)
                            </a>
                            <span class="text-xs tabular-nums text-muted-foreground">$(score.get())</span>
                        }
                    </div>
                    <div class="min-w-0">
                        <span class="mr-1 text-xs tabular-nums text-muted-foreground">(format!("{}.", index + 1))</span>
                        <a href=(target) class="font-medium hover:underline">(item.title.clone())</a>
                        match item.url.as_deref().map(domain_of) {
                            Some(domain) => <span class="ml-1 text-xs text-muted-foreground">"(" (domain) ")"</span>,
                            None => "",
                        }
                        <p class="mt-1 flex items-center gap-1.5 text-xs text-muted-foreground">
                            avatar(name: item.author.clone())
                            (item.author.clone()) " - " (time_ago(item.published_at)) " - "
                            <a href=(format!("/items/{}", item.id)) class="hover:underline">(comment_count.to_string()) " comments"</a>
                        </p>
                    </div>
                </li>
            }
        </ol>

        match next {
            // a link, not a button: the page is bookmarkable and the browser's
            // back button is the previous page
            Some(href) => <a
                href=(href)
                class="mt-4 inline-block text-sm text-muted-foreground underline underline-offset-2 transition-colors hover:text-foreground"
            >"More"</a>,
            None => "",
        }
    }
}

/// returns the article's score after the vote. casting the same direction
/// twice clears it, which is what the caller's optimistic update mirrors.
#[procedure]
pub(crate) async fn vote_item(cx: &Cx, item_id: f64, value: f64) -> Result<f64> {
    #[expect(clippy::cast_possible_truncation)]
    let id = item_id as i64;
    let Some(user) = current_user(cx).await? else {
        return Err(unauthorized().into());
    };

    let direction: i16 = if value > 0.0 { 1 } else { -1 };
    let pool: &PgPool = app_context(cx);
    Ok(votes::cast(pool, user.id, id, direction).await?.unwrap_or(0.0))
}
