use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, View, class, component, view},
};

use crate::content::avatar_color;

#[component]
pub async fn avatar(cx: &Cx, name: String, #[default] mut attrs: Attributes) -> Result<impl View> {
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    Ok(view! {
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
    })
}
