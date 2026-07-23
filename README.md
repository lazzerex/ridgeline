# Ridgeline

A Hacker News style link and discussion board, built to exercise as much of [Topcoat](https://github.com/tokio-rs/topcoat) as reasonably fits into one small application.

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-orange?logo=rust&logoColor=white">
  <img alt="Topcoat" src="https://img.shields.io/badge/Framework-Topcoat-000000">
  <img alt="Tokio" src="https://img.shields.io/badge/Runtime-Tokio-blue?logo=rust&logoColor=white">
  <img alt="Tailwind CSS" src="https://img.shields.io/badge/Tailwind_CSS-v4-38B2AC?logo=tailwindcss&logoColor=white">
  <img alt="Serde" src="https://img.shields.io/badge/Serde-serialization-9c27b0">
  <img alt="pulldown-cmark" src="https://img.shields.io/badge/Markdown-pulldown--cmark-informational">
  <img alt="Status" src="https://img.shields.io/badge/status-demo%20project-lightgrey">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

## What this is

Ridgeline is a small, fully server rendered link board: submit a link or a text post, vote it up, comment on it, filter by tag, search it live, and read it back over RSS. There is no database and no login. State lives in process memory and resets on restart, a deliberate choice for a demo of this size rather than a corner cut around a missing framework feature.

The project exists to answer one question: what does it actually feel like to build a real, if small, application with Topcoat, an early stage, server rendered Rust framework from the Tokio project. It is the basis for a blog post about that experience, including the rough edges found along the way.

## Tech stack

| Layer | Choice |
| --- | --- |
| Language | Rust (stable toolchain, 2024 edition) |
| Web framework | Topcoat (routing, layouts, reactivity, cookies, procedures) |
| Async runtime | Tokio |
| Styling | Tailwind CSS v4, built through Topcoat's own Tailwind integration |
| Fonts | Fontsource (Geist), served through Topcoat's font pipeline |
| Icons | Iconify (Feather icon set) |
| Markdown | pulldown-cmark, for item bodies and comments |
| Serialization | Serde, for cookies and query parameters |

## Features demonstrated

- Module based routing discovered automatically from the file tree (`module_router!`), with nested layouts, an explicit path override for `/rss.xml`, and a request logging middleware layer.
- Typed path and query parameters, including the borrowed-error pattern Topcoat uses for query parsing.
- Live search and tag filtering through a `#[shard]`, a server rendered fragment that refetches over the network as its inputs change, with no full page reload.
- Client interactivity, upvoting and the dark mode toggle, through Topcoat's `signal` and `#[procedure]` primitives: state lives in a signal, a click handler calls a server procedure, and the DOM updates in place.
- A typed, unsigned cookie store for tracking which items a browser has already upvoted, stamped with a per process epoch so a stale cookie from a previous run cannot be mistaken for a real vote.
- Plain HTML form submission for creating items and posting comments, with server side validation and a post/redirect/get pattern back to the item page.
- A recursive comment tree renderer, boxed to satisfy Rust's rules against unbounded recursion in async functions.
- A branded 404 page, rendered by intercepting the framework's not-found error inside a layout.
- A custom RSS feed route with hand rolled XML escaping.
- Topcoat's generated UI components (button, card, input, label, textarea, badge), Tailwind CSS, Fontsource, and Iconify, wired together through the framework's build pipeline.

See the [project notes](#notes-on-topcoat) below for what was deliberately left out and why.

## Project layout

```
src/app.rs                 root layout, front page, theme and vote helpers, shared procedures
src/app/items.rs            nested layout for /items/* (breadcrumb)
src/app/items/id.rs           /items/{item_id}   item detail, comment form, upvote
src/app/submit.rs               /submit            submission form and handler
src/app/about.rs                  /about
src/app/api/health.rs               /api/health
src/app/rss.rs                       /rss.xml
src/board.rs                          in-memory item and comment store, Markdown rendering, comment tree
src/components/                        generated UI components (button, card, input, label, textarea, badge)
styles.css                               Tailwind entry point and design tokens
```

## Running it

Ridgeline depends on the Topcoat framework source as a local path dependency, pinned this way because the framework is pre-1.0 and still moving. It expects a sibling checkout:

```
topcoat-framework/
  topcoat/         framework source
  topcoat-blog/    this project
```

With that layout in place:

```
cd topcoat-blog
topcoat dev
```

Then open `http://127.0.0.1:3000`.

## Notes on Topcoat

A few things worth knowing if you read the code or build on top of it:

- `asset!()` loses its build time scanner marker when called from a binary crate on this toolchain (reproduced with the framework's own examples). The stylesheet and favicon are served through plain routes with `include_str!` and `include_bytes!` instead of `Asset`/`AssetBundle`, with a comment at the call site explaining why.
- Topcoat's browser runtime only hydrates inside `document.body`. A `signal` declared before the `<html>` tag renders its marker comment outside that scan root, which throws on the first reference and silently kills hydration for the entire page, not just the one binding. The fix was to declare page level signals inside `<body>` and bind the dark mode class and scroll listener to a wrapper element rather than `<html>`/`<body>` themselves.
- Event handler closures must be non-`move` `async` closures, since `EventHandlerFn` requires `Fn`. That means anything a click handler references has to be safe to borrow, not owned and moved, which in practice means putting it in a `signal` rather than a plain local: a plain captured local's borrow cannot outlive the render that declared it.
- A bare `#[query_params]`, without an `error = ...` attribute, returns a borrowed error that cannot cross the `?` operator into a page's `'static` bounded error type. `.ok()` works around it for flags that are safe to ignore when malformed.
- Signals declared inside a `for` loop, one per list item, work correctly, including through repeated shard refetches. An earlier debugging session mistook this for a framework limitation; it was actually a symptom of the hydration scan root issue above, not a separate one.

Sessions, signed or private cookie jars, and Topcoat's Tower layer integration are not exercised here; the app has no login and no need for signed state beyond the vote cookie.

## License

This project is a demonstration app and is not published as a crate. Topcoat itself is MIT licensed; see [tokio-rs/topcoat](https://github.com/tokio-rs/topcoat) for details.
