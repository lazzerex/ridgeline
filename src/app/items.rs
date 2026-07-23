mod id;

use topcoat::{Result, router::layout, view::view};

#[layout]
async fn items_layout(slot: Result) -> Result {
    view! {
        <a href="/" class="mb-4 inline-block text-sm text-muted-foreground hover:text-foreground">"< Back to board"</a>
        (slot?)
    }
}
