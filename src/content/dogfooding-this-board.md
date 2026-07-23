The best way to find out whether a framework's pitch survives contact with a real app is to build a real app. This link board is that app -- entirely server-rendered by Topcoat, with just enough interactivity to exercise the parts of the framework a "hello world" never touches. Here's what's actually wired up.

## Routes, from the module tree

There's no route table to maintain. `src/app.rs` calls `module_router!()`, and every `#[page]`, `#[layout]`, `#[layer]`, and `#[route]` reachable from that module is discovered and registered:

```text
src/app.rs               -> /                         (root layout + ranked front page)
src/app/items/id.rs        -> /items/{item_id}          GET  (item + comments)
                                                          POST (add a comment)
src/app/submit.rs           -> /submit                   GET  (submission form)
                                                          POST (create an item)
src/app/about.rs              -> /about
src/app/api/health.rs           -> GET /api/health
src/app/rss.rs                    -> GET /rss.xml         (explicit path override)
```

The `id` module under `items/` declares `#[path_param] struct ItemId(u64)`, and because the parameter lives inside `module_router!`, that module's own segment *becomes* `{item_id}` -- no placeholder string to keep in sync by hand. The same file also holds a `#[route(POST)]` for adding a comment: a page and a route can share a module-derived path as long as their HTTP methods differ.

A single `#[layer]` in `app.rs` wraps every request in a timing log line -- a small, honest use of the layer primitive for something that genuinely is cross-cutting infrastructure, rather than reaching for it to smuggle in request-scoped data that a plain `cx`-taking function would handle better.

## No database, on purpose

Items, comments, and vote counts live in a `Board` struct: a couple of `Mutex<Vec<T>>`s behind an atomic id counter, registered once with `.app_context(Board::seeded())` and read back everywhere with `app_context::<Board>(cx)`. Everything resets on restart. That's the honest tradeoff for a demo, not a corner cut -- Topcoat's own roadmap still lists a more finished Toasty integration as future work, so reaching for a real ORM here would have meant building around a gap rather than through it.

## Rendering a comment tree with `Box::pin`

Comments nest, and the natural way to render a tree is recursion. The catch: `view!` needs an async context to run its component calls, and Rust rejects unboxed recursion in an `async fn` outright -- the compiler can't compute a finite size for a future that (indirectly) contains itself. The tree renderer isn't a `#[component]` (it takes a slice of already-fetched comments, not props to fetch its own data), just a plain `async fn` that calls `view!` directly, with the request context passed in explicitly, and the recursive call boxed to break the cycle:

```rust
pub async fn render_comments(cx: &Cx, comments: &[Comment], parent_id: Option<u64>, depth: u32) -> Result {
    let children: Vec<&Comment> = comments.iter().filter(|c| c.parent_id == parent_id).collect();

    let mut rendered = Vec::new();
    for comment in children {
        let subtree = Box::pin(render_comments(cx, comments, Some(comment.id), depth + 1)).await?;
        rendered.push((comment, subtree));
    }

    view! {
        cx =>
        for (comment, subtree) in rendered {
            <div class="mt-3 border-l border-border pl-3">
                <p>(comment.author.clone())</p>
                (subtree)
            </div>
        }
    }
}
```

`Box::pin` moves each recursive call's future onto the heap, so the compiler no longer needs to size it inline -- the one-line fix Rust's own recursion error points you toward, once you know to reach for it.

## Finding out where the server is actually needed

The front page renders its list two ways at once, deliberately:

- Tag pills read `?tag=...` through `#[query_params]` and narrow the list **during the server render** -- plain links, no JavaScript required, bookmarkable and shareable as a URL.
- A search box narrows the same list live, via a `#[shard]` that re-runs server-side on every keystroke and swaps in fresh rows, the same pattern as the search example in Topcoat's own docs.

Neither approach is "better"; they're solving different problems. The query-param version works with JavaScript off and costs nothing beyond a normal page load. The shard version is nicer to type into, at the cost of an API endpoint and a signal. Having both side by side on one page made the tradeoff concrete in a way reading the docs alone didn't.

The upvote button is a third pattern again: a `#[procedure]`, called from a click handler, that increments the score on the server and returns the new value, which a signal then displays without a page reload -- no markup swap needed, just one number changing.

## The rest of the surface

- **Theme toggle**: a `#[memoize]`d `theme(cx)` reads a `theme` cookie once per request; a `#[procedure]` flips and re-persists it; a signal mirrors the result instantly. Nearly identical to the theme-toggle example in Topcoat's own cookie docs, just moved from a plain route to a procedure so the switch flips without a navigation.
- **Submitting and commenting**: both go through ordinary HTML `<form>` POSTs handled by `#[route]` handlers using `Form<T>`, not JavaScript -- the same request/response model as any server-rendered app, because neither action benefits from being fancier than that.
- **Topcoat UI**: `button`, `card`, `input`, `label`, and `badge` were vendored with `topcoat ui add` straight into `src/components/`, restyled only where the defaults didn't fit, and left alone everywhere else.
- **Assets, fonts, icons**: the Tailwind stylesheet, the Fontsource-hosted Geist font, and the Feather icon set are all declared in Rust and served as content-hashed assets -- no `npm install` anywhere in this repository.
- **`class!` and `attributes!`**: the nav highlights the current section with `class!("nav-link", "nav-link-active" if active)`, and the vote/toggle buttons forward `attrs: attributes! { ... }` into the vendored `button` component rather than fighting its API.

What's conspicuously *not* here: no login system, so submissions and comments are attributed to a free-text author field instead of an account. Topcoat's roadmap still lists authentication as future work, and bolting on a homemade version here would have meant building around that gap instead of just being upfront about it.
