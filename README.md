<div align="center">

# Ridgeline

**A Hacker News style link and discussion board, built on [Topcoat](https://github.com/tokio-rs/topcoat), Tokio's server rendered Rust framework.**

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024_edition-CE422B?logo=rust&logoColor=white">
  <img alt="Topcoat" src="https://img.shields.io/badge/Topcoat-v0.5-000000">
  <img alt="Tokio" src="https://img.shields.io/badge/Tokio-async_runtime-0B7261?logo=rust&logoColor=white">
  <img alt="Serde" src="https://img.shields.io/badge/Serde-1.0-9C27B0">
</p>
<p>
  <img alt="pulldown-cmark" src="https://img.shields.io/badge/pulldown--cmark-0.13-4B8BBE">
  <img alt="ammonia" src="https://img.shields.io/badge/ammonia-4-2E7D32">
  <img alt="Render" src="https://img.shields.io/badge/Render-deployed-46E3B7?logo=render&logoColor=white">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

</div>

## What this is

Ridgeline is a fully server rendered link board: submit a link or a text post, vote it up, comment on it, filter by tag, search it live, and read it back over RSS. Every page is HTML from the server, with small islands of interactivity rather than a client side application.

It began as an exercise in how much of Topcoat's surface fits into one small app, and is being hardened from a demo into something that can run in production. State currently lives in process memory and resets on restart; moving it into PostgreSQL is the next milestone.

## Tech stack

| Layer | Choice |
| --- | --- |
| Language | Rust, stable toolchain, 2024 edition |
| Web framework | Topcoat, pinned to an exact revision |
| Async runtime | Tokio |
| Styling | Tailwind CSS v4, through Topcoat's Tailwind integration |
| Fonts | Fontsource (Geist), through Topcoat's font pipeline |
| Icons | Iconify, Feather set |
| Markdown | pulldown-cmark, for item bodies and comments |
| Sanitization | ammonia, over all rendered Markdown |
| Serialization | Serde, for cookies and query parameters |
| Hosting | Render, single instance |

## Features

- Module based routing derived from the file tree (`module_router!`), with nested layouts, an explicit path override for `/rss.xml`, and a root middleware layer.
- Typed path and query parameters.
- Live search and tag filtering through a `#[shard]`, a server rendered fragment that refetches as its inputs change, with no full page reload.
- Voting and the dark mode toggle through `signal` and `#[procedure]`: state lives in a signal, a click calls a server procedure, and the DOM updates in place.
- Votes as rows keyed on `(user_id, article_id)`, so a vote belongs to an account rather than to a browser. Voting requires an account; anonymous visitors get a link to sign in. Casting the same direction twice clears the vote, and the article's score is recomputed from the rows behind it rather than adjusted by a delta.
- Plain HTML forms for items and comments, with server side validation and post/redirect/get.
- A recursive comment tree renderer, boxed to satisfy Rust's rules against unbounded recursion in async functions.
- A branded 404, rendered by catching the framework's not-found error inside a layout via `not_found!`.
- A custom RSS feed with hand rolled XML escaping.
- Content hashed assets (stylesheet, favicon, runtime) served from Topcoat's asset bundle.

## Security

- **Markdown is sanitized.** pulldown-cmark passes raw HTML through verbatim and does not restrict link schemes, so its output is treated as untrusted and cleaned with ammonia before it is written unescaped.
- **Submitted URLs are scheme checked** server side against an `http`/`https` allowlist, so a `javascript:` or `data:` URL cannot become an executable `href`.
- **Cross origin writes are rejected** by Topcoat's origin policy.
- **Writes are rate limited** per client with a token bucket, keyed on the rightmost `X-Forwarded-For` entry, which is the only one a reverse proxy vouches for. Refusals carry `Retry-After`.
- **Every user supplied field is length capped** server side, with matching `maxlength` on the inputs.
- **Cookies are `HttpOnly`, `SameSite=Lax`, and scoped to `/`.**
- Shared state recovers from mutex poisoning, so one panicking request cannot wedge every later one.

## Project layout

```
src/main.rs                router assembly and app context
src/app.rs                 root layout, front page, cookie jar, rate limited layer
src/app/items.rs           nested layout for /items/*
src/app/items/id.rs        /items/{item_id}  detail, comments, upvote
src/app/submit.rs          /submit           form and handler
src/app/about.rs           /about
src/app/api/health.rs      /api/health
src/app/rss.rs             /rss.xml
src/board.rs               in-memory store, Markdown rendering, comment tree
src/rate_limit.rs          per client token bucket
src/components/            UI components (generated, plus a hand written avatar)
styles.css                 Tailwind entry point and design tokens
scripts/                   smoke and browser regression checks
render.yaml                deployment configuration
```

## Running it

Topcoat is pinned to an exact git revision, so nothing needs to be checked out alongside this repository.

```
topcoat dev
```

Then open `http://127.0.0.1:3000`.

For a build without the dev server, note that `cargo build` alone does not stage the asset bundle, and the bundle is now the only source of the stylesheet:

```
cargo build --release
topcoat asset bundle --release
./target/release/ridgeline
```

## Testing

```
cargo test                       unit tests: sanitization, URL validation, rate limiting
powershell scripts/smoke.ps1     routes, error pages, assets, write protection
node scripts/hydration-check.mjs browser checks over the DevTools protocol
```

Both scripts accept a base URL, so they can run against a deployment as well as a local server.

The browser check exists because a Topcoat hydration failure is silent: the first bad signal reference throws mid treewalk, every interactive feature after it stops working, and the server rendered HTML still looks correct. Route level checks return 200 for a completely dead page. It has no npm dependencies, using Node's built in WebSocket client to drive Edge directly.

## Deployment

Deployed on Render as a single instance, described by [`render.yaml`](render.yaml). Two things are easy to get wrong:

- The `topcoat-cli` revision in the build command must match the Topcoat revision in `Cargo.toml`. A mismatch produces an unstyled site rather than a failed build.
- `HOST` must be `0.0.0.0`. Topcoat binds `127.0.0.1` by default, which Render's port scan cannot reach.

Autoscaling must stay off while board state is an in-process mutex, since a second instance would serve a different board.

## Notes on Topcoat

Things worth knowing if you read the code or build on it:

- **The browser runtime only hydrates inside `document.body`.** A `signal` declared before `<html>` renders its marker comment outside that scan root, which throws on first reference and silently kills hydration for the whole page, not just the one binding. Page level signals are declared inside `<body>`, with the dark mode class and scroll listener bound to a wrapper element rather than `<html>`/`<body>`.
- **`CookieStore::commit` writes without a `Path`.** A cookie set inside a `#[procedure]` therefore scopes itself to `/_topcoat/procedures/...` and is never sent back to a page. This silently broke vote deduplication until every cookie was routed through a jar applying `default_path("/")`.
- **A bool bound to a `data-` attribute renders as a boolean attribute**, present or absent, with no value. Tailwind's `data-[key=value]` variants need a literal string, so the binding produces `"true"`/`"false"` explicitly.
- **Event handler closures must be non-`move` `async` closures**, since `EventHandlerFn` requires `Fn`. Anything a click handler references has to be safe to borrow, which in practice means a `signal` rather than a plain local.
- **A bare `#[query_params]`**, without `error = ...`, returns a borrowed error that cannot cross `?` into a page's `'static` bounded error type. `.ok()` works for flags that are safe to ignore when malformed.
- **Signals declared inside a `for` loop** work correctly, including across shard refetches. An earlier debugging session mistook this for a framework limitation; it was a symptom of the hydration scan root issue above.
- **`asset!()` in a binary crate works** as of the pinned revision. It did not on Topcoat 0.4 with this toolchain, which previously forced the stylesheet and favicon through `include_str!`/`include_bytes!` routes.

Sessions, signed and private cookie jars, and Topcoat's Tower integration are not exercised here yet.

## License

MIT. Topcoat itself is MIT licensed; see [tokio-rs/topcoat](https://github.com/tokio-rs/topcoat).
