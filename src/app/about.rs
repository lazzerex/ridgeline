use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, attributes, view},
};

use crate::components::card::{card, card_content, card_header, card_title};

#[page]
async fn about(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <h1 class="text-2xl font-bold tracking-tight">"About"</h1>

        card(
            attrs: attributes! { class="mt-6" },
            card_header(card_title("What this is"))
            card_content(
                <p class="text-sm text-muted-foreground">
                    "Ridgeline is a link-and-discussion board built on "
                    <a href="https://github.com/tokio-rs/topcoat" class="underline underline-offset-2">"Topcoat"</a>
                    ", Tokio's early-stage, server-rendered Rust framework. Submissions, votes, and comments are stored in "
                    "PostgreSQL, so they survive a restart. Reading is open to everyone; submitting and commenting need an account."
                </p>
            )
        )

        card(
            attrs: attributes! { class="mt-4" },
            card_header(card_title("What it exercises"))
            card_content(
                <ul class="list-disc space-y-1 pl-5 text-sm text-muted-foreground">
                    <li>"Module-based routing, nested layouts, and a request-logging layer"</li>
                    <li>"A live search " <code class="rounded bg-foreground/5 px-1">"#[shard]"</code> " and a bookmarkable " <code class="rounded bg-foreground/5 px-1">"?tag="</code> " filter, side by side"</li>
                    <li>"Upvotes and the theme toggle via " <code class="rounded bg-foreground/5 px-1">"#[procedure]"</code> ", both signal-backed"</li>
                    <li>"Session authentication with " <code class="rounded bg-foreground/5 px-1">"argon2"</code> " hashing, storing only a token hash"</li>
                    <li>"A repository layer over " <code class="rounded bg-foreground/5 px-1">"sqlx"</code> " with compile-time checked queries"</li>
                    <li>"Plain HTML forms for submitting items and comments, with server-side validation"</li>
                    <li>"A branded 404 page and a scroll-driven reading-progress bar (via " <code class="rounded bg-foreground/5 px-1">"raw!"</code> ")"</li>
                    <li>"A recursive comment-tree renderer, boxed to satisfy Rust's async recursion rules"</li>
                    <li>"Topcoat UI components, Tailwind, Fontsource, Iconify, and a custom RSS route"</li>
                </ul>
            )
        )
    })
}
