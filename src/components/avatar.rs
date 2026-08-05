// hand-written, not from the topcoat ui registry
use topcoat::{
    Result,
    view::{Attributes, class, component, view},
};

use crate::content::avatar_color;

/// Author initial on a hue derived from the name.
///
/// The background is an inline style because the hue is computed at runtime and
/// tailwind only emits classes it can see in the source at build time.
#[component]
pub async fn avatar(name: String, #[default] mut attrs: Attributes) -> Result {
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    view! {
        <span
            class=(class!(
                "inline-flex size-4 shrink-0 items-center justify-center rounded-full \
                 text-[9px] font-semibold text-white",
                attrs.remove("class"),
            ))
            style=(format!("background: {}", avatar_color(&name)))
            aria-hidden="true"
            (attrs)
        >
            (initial)
        </span>
    }
}
