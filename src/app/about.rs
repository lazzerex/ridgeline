use topcoat::{
    Result,
    router::page,
    view::{attributes, view},
};

use crate::components::card::{card, card_content, card_header, card_title};

#[page]
async fn about() -> Result {
    view! {
        <h1 class="text-2xl font-bold tracking-tight">"About"</h1>

        card(
            attrs: attributes! { class="mt-6" },
            card_header(card_title("What this is"))
            card_content(
                <p class="text-sm text-muted-foreground">
                    "Ridgeline is a small link-and-discussion board, built to exercise "
                    <a href="https://github.com/tokio-rs/topcoat" class="underline underline-offset-2">"Topcoat"</a>
                    ", Tokio's early-stage, server-rendered Rust framework. Submissions, votes, and comments live in "
                    "process memory (see " <code class="rounded bg-foreground/5 px-1">"src/board.rs"</code> "), so they reset on restart -- "
                    "there is no database and no login, both deliberate choices for a demo this size rather than corners cut around missing framework features."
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
                    <li>"A typed cookie store tracking which items this browser already upvoted"</li>
                    <li>"Plain HTML forms for submitting items and comments, with server-side validation"</li>
                    <li>"A branded 404 page and a scroll-driven reading-progress bar (via " <code class="rounded bg-foreground/5 px-1">"raw!"</code> ")"</li>
                    <li>"A recursive comment-tree renderer, boxed to satisfy Rust's async recursion rules"</li>
                    <li>"Topcoat UI components, Tailwind, Fontsource, Iconify, and a custom RSS route"</li>
                </ul>
            )
        )
    }
}
