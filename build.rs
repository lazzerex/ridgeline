fn main() {
    // `styles.css` is installed by `topcoat ui init`; it carries the
    // `@import "tailwindcss"` directive plus the theme's design tokens.
    topcoat::tailwind::BuildConfig::new()
        .input("styles.css")
        .render()
        .unwrap();

    // Stage the Feather icon set for the `iconify_icon!` references in src/.
    topcoat::icon::iconify::BuildConfig::new()
        .icon_set("feather")
        .stage()
        .unwrap();
}
