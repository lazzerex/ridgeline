Most Rust web stacks make you choose a side early. Pick Axum or Actix and you own the HTTP layer but you're on your own for templating, bundling, and interactivity. Pick a Rust-to-wasm frontend framework like Leptos or Dioxus and you get reactivity, but now you're compiling and shipping a wasm bundle, and your server and client code live in two different mental models stitched together by feature flags.

Topcoat, a new framework from the Tokio team, tries something else: stay entirely server-rendered, and only ship JavaScript when a piece of interactivity genuinely calls for it, generated automatically from the same Rust you already wrote.

## The pitch in one example

```rust
use topcoat::{
    Result,
    router::{Router, RouterBuilderDiscoverExt, page},
    view::{component, view},
};

#[tokio::main]
async fn main() {
    topcoat::start(Router::builder().discover().build()).await.unwrap();
}

#[page("/")]
async fn home() -> Result {
    view! {
        <!DOCTYPE html>
        <html>
            <body>
                hello(name: "World")
            </body>
        </html>
    }
}

#[component]
async fn hello(name: &str) -> Result {
    view! { <h1>"Hello, " (name) "!"</h1> }
}
```

That's the whole app. `#[page]` registers a route, `view!` is HTML with Rust escape hatches, and `#[component]` is just an async function. No router config file, no separate template engine, no build step for the markup.

## What makes it different

**Components can talk to the database directly.** Because everything renders on the server, a component is free to be `async` and `await` a query. There is no API layer to design, version, or keep in sync with a frontend -- the component *is* the data-fetching and the markup, together.

**Interactivity doesn't require a round trip, or a wasm bundle.** A `$(...)` block in a `view!` is ordinary, type-checked Rust that Topcoat compiles twice: once to run on the server for the initial HTML, and once to equivalent JavaScript that ships with the page. Signals declared with `signal name = value;` hold browser-side state, and `$(...)` expressions that read a signal re-run in the browser the moment it changes -- no server involved, no wasm, no client bundler.

```rust
view! {
    signal open = false;

    <button @click=$(|_e| open.set(!open.get()))>"What is Topcoat?"</button>
    <p :hidden=$(!open.get())>"A full-stack Rust framework."</p>
}
```

When an update genuinely needs the server -- fresh search results, a recalculated total -- you reach for a `#[shard]`: a component that re-renders server-side whenever one of its `$(...)` arguments changes, with the new HTML swapped into place. It's the same mental model as a normal component, just re-triggered from the browser instead of only at page load.

**Routes can come from your file layout.** `module_router!()` turns your module tree into your route tree: `src/app/posts/id.rs` becomes `/posts/{id}`, `src/app/about.rs` becomes `/about`, and a `_`-prefixed module like `_marketing` contributes a shared layout without adding a URL segment. You can still register routes by hand when you want an explicit path.

**The UI kit is vendored, not installed.** `topcoat ui add button` copies `button.rs` straight into your project. There's no opaque component library to work around -- if you don't like how a component looks or behaves, you edit the file. Every component reads from a small set of Tailwind design tokens, so restyling the whole set is a matter of editing `styles.css` once.

## Where it stands today

Topcoat is explicit about being early-stage: the README says so in bold, right under the tagline. The client runtime in particular is described as "highly experimental" -- the `$(...)` vocabulary today covers a deliberately small subset of Rust (numbers, strings, bools, options, results, signals, and a handful of methods on each), with a `raw!` escape hatch for the JavaScript it doesn't yet reach. The roadmap lists real gaps: authentication, background jobs, static export, and streaming SSR are all still "planned," not shipped.

That's the trade you're making by picking it up now: fewer guardrails, a smaller ecosystem, and APIs that will move. What you get in exchange is a framework that treats "server-rendered by default, reactive by exception" as a first-class design, rather than reactivity-first with SSR bolted on.

This blog is itself a small proof of that idea in practice -- module-routed pages, a live search box backed by a shard, a like button backed by a server procedure, and a theme toggle that persists through a cookie, all without a `package.json` in sight. The next two posts dig into how the reactivity actually works, and then walk through this site's own source.
