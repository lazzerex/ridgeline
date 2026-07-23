The headline claim of Topcoat's runtime is that a single Rust expression can run on the server *and* in the browser without you writing it twice. That sounds like it should require a wasm bundle. It doesn't. Here's what's actually happening.

## `$(...)` compiles twice

A runtime expression written `$(...)` inside `view!` desugars to the `expr!` macro. At compile time, `expr!` looks at the Rust expression inside the parentheses and emits two things from it:

1. Ordinary Rust, evaluated once on the server to produce the initial HTML.
2. An equivalent JavaScript translation, serialized alongside the page, ready to re-run in the browser with no server involvement.

```rust
view! {
    <p>"The answer: " $(1.0 + 2.0)</p>
}
```

For a static expression like that one, the second half is pointless -- the answer is always `3`, so the browser never needs to recompute it. Expressions earn their keep once they read something that changes after the page has loaded: a signal.

## Signals are browser-side state, seeded by the server

```rust
view! {
    signal count = 0.0;

    <p>"Count: " $(count.get())</p>
}
```

`signal count = 0.0;` evaluates `0.0` once, server-side, and serializes it into the page. The browser picks it up as a reactive cell. From then on, any `$(...)` expression that calls `count.get()` is tracked: when something calls `count.set(...)`, every expression that read `count` re-runs *in the browser*, patching just the DOM nodes it produced. The rest of the page is untouched, and no request was made.

Nothing mutates `count` in the snippet above, though -- signals are read with `.get()` and written with `.set()`, and both only work inside a `$(...)` expression. Writing happens in event handlers.

## `@` handlers close the loop

An attribute starting with `@` -- `@click`, `@input`, any DOM event name -- takes a runtime expression evaluating to a closure. The closure runs in the browser each time the event fires, and it's where signals actually change:

```rust
view! {
    signal count = 0.0;

    <button @click=$(|_e| count.set(count.get() + 1.0))>"+1"</button>
    <p>"Count: " $(count.get())</p>
}
```

Click, closure runs, signal updates, the text re-renders -- entirely client-side. The closure argument mirrors the DOM `Event`: `e.target.value`, `e.key`, `e.prevent_default()`, and so on, which is what makes the classic controlled-input pattern fall out naturally:

```rust
view! {
    signal name = String::new();

    <input
        :value=$(name.get())
        @input=$(|e: Event| name.set(e.target.value))
    >

    <p>"Hello, " $(name.get()) "!"</p>
}
```

That `:value` is a **bind attribute** -- anything starting with `:` keeps an attribute in sync with an expression, re-applying it whenever a signal it reads changes. Pairing `:value` with `@input` is what makes the input show the signal *and* write every keystroke back into it.

## A deliberately small vocabulary

None of this works by embedding a Rust interpreter in the browser. `expr!` only accepts a fixed, narrow vocabulary because everything inside `$(...)` has to mean the same thing in Rust and in JavaScript: `f64` arithmetic and comparisons (all numbers are `f64` -- write `1.0`, not `1`), `bool` logic, a handful of `String`/`&str` methods, `Option`/`Result` combinators, tuples of the above, and `Signal::get`/`set`. Closures, `if`/`else`, blocks with `let`, loops, and `.await` are supported as control flow; `match`, integer literals, and struct literals are not.

When you hit that ceiling, `raw!` is the escape hatch: hand-written JavaScript, with an optional Rust fallback for the server-side evaluation.

```rust
$({
    let n = name.get();
    raw!("${n}.toUpperCase()", n.to_uppercase())
})
```

The `${n}` interpolates the JS-side binding `n`; the second argument, `n.to_uppercase()`, is what the server runs instead, since it obviously can't execute JavaScript. Keeping the two sides equivalent is on you -- the macro can't check that for you the way it type-checks the rest of the expression.

## When the *server* needs to be involved

Signals and `$(...)` cover client-only state. Two more primitives cover the cases where the browser genuinely needs the server:

- A **procedure** (`#[procedure]`) is an async server function called from inside a `$(...)` closure like `double(count.get()).await`. It's a real HTTP request under the hood -- arguments travel to the server, the function runs there, and the result comes back to update a signal.
- A **shard** (`#[shard]`) is a component that re-renders *on the server* whenever one of its arguments -- themselves `$(...)` expressions -- changes in the browser. The returned HTML replaces the shard's previous output in place.

```rust
#[shard]
async fn search_results(cx: &Cx, query: String) -> Result {
    let products = search_products(cx, &query).await?;
    view! {
        for product in products {
            <div>(product)</div>
        }
    }
}

view! {
    signal query = String::new();

    <input @input=$(|e: Event| query.set(e.target.value))>

    search_results(query: $(query.get()))
}
```

Type as usual, and each keystroke sends the current query to the server, re-runs `search_results`, and swaps the fresh markup in -- the same database-backed component you'd write for the initial page load, just re-invoked live. Both procedures and shards are exposed as ordinary API endpoints, so their arguments arrive from the network like any request body: treat them as untrusted input, the same as a form post.

Taken together, the four primitives -- signals, `@` handlers, procedures, and shards -- cover a surprising amount of ground without ever asking you to reach for a separate frontend framework, or compile Rust to wasm. The next post walks through where each of them actually shows up in this blog's own source.
