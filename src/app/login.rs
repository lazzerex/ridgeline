use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page, query_params, route,
    },
    view::{attributes, view},
};

use crate::{
    auth::{MAX_PASSWORD, log_in, verify_password},
    components::{button::button, input::input, label::label},
    repo::users,
};

#[query_params]
struct LoginError {
    error: Option<String>,
}

#[page]
async fn login_form(cx: &Cx) -> Result {
    let error = query_params::<LoginError>(cx).ok().and_then(|q| q.error.clone());

    view! {
        <h1 class="text-2xl font-bold tracking-tight">"Sign in"</h1>
        <p class="mt-2 text-sm text-muted-foreground">
            "No account yet? " <a href="/register" class="underline underline-offset-2">"Create one"</a> "."
        </p>

        match error.as_deref() {
            // one message for both causes: naming which half was wrong tells an
            // attacker which usernames exist
            Some("invalid") => <p class="mt-4 text-sm text-destructive">"Incorrect username or password."</p>,
            _ => "",
        }

        <form method="post" class="mt-6 flex flex-col gap-3">
            label(attrs: attributes! { for="login-identifier" }, "Username or email")
            input(attrs: attributes! {
                id="login-identifier" name="identifier" required=(true) autocomplete="username"
            })

            label(attrs: attributes! { for="login-password" }, "Password")
            input(attrs: attributes! {
                id="login-password" name="password" type="password" required=(true)
                maxlength=(MAX_PASSWORD.to_string()) autocomplete="current-password"
            })

            <div>
                button(attrs: attributes! { type="submit" }, "Sign in")
            </div>
        </form>
    }
}

#[derive(serde::Deserialize)]
struct Credentials {
    identifier: String,
    password: String,
}

#[route(POST)]
async fn authenticate(cx: &Cx, Form(form): Form<Credentials>) -> Result<SeeOther> {
    let pool: &PgPool = app_context(cx);
    let found = users::find_for_login(pool, form.identifier.trim()).await?;

    // verify even when no user matched, so a missing account and a wrong
    // password take comparable time
    let (user, stored) = match found {
        Some(pair) => pair,
        None => {
            verify_password(&form.password, DUMMY_HASH);
            return Ok(see_other("/login?error=invalid"));
        }
    };

    if !verify_password(&form.password, &stored) {
        return Ok(see_other("/login?error=invalid"));
    }

    log_in(cx, user.id).await?;
    Ok(see_other("/"))
}

/// A real argon2 hash, so the no-such-user path does the same work as a failed
/// password check instead of returning immediately.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHR2YWx1ZQ$\
    XmZ2M2NPZDVtYlpVZWJhSjhqWDVLbUxwUXN0V3ZOeQ";
