mod item_id;

use topcoat::{
    Result,
    context::Cx,
    router::{Slot, layout},
    view::{View, view},
};

#[layout]
async fn items_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <a href="/" class="mb-4 inline-block text-sm text-muted-foreground hover:text-foreground">"< Back to board"</a>
        (slot)
    })
}
