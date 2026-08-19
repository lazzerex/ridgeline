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
    auth::{MAX_PASSWORD, MIN_PASSWORD, hash_password, log_in},
    components::{button::button, input::input, label::label},
    repo::users::{self, CreateError},
};

#[query_params]
struct RegisterError {
    error: Option<String>,
}

#[page]
async fn register_form(cx: &Cx) -> Result {
    let error = query_params::<RegisterError>(cx)
        .ok()
        .and_then(|q| q.error.clone());

    view! {
        <h1 class="text-2xl font-bold tracking-tight">"Create an account"</h1>
        <p class="mt-2 text-sm text-muted-foreground">
            "Already have one? " <a href="/login" class="underline underline-offset-2">"Sign in"</a> "."
        </p>

        match error.as_deref() {
            Some("taken") => <p class="mt-4 text-sm text-destructive">"That username or email is already registered."</p>,
            Some("username") => <p class="mt-4 text-sm text-destructive">"Username must be 2 to 32 characters."</p>,
            Some("email") => <p class="mt-4 text-sm text-destructive">"That does not look like an email address."</p>,
            Some("password") => <p class="mt-4 text-sm text-destructive">(format!("Password must be at least {MIN_PASSWORD} characters."))</p>,
            _ => "",
        }

        <form method="post" class="mt-6 flex flex-col gap-3">
            label(attrs: attributes! { for="register-username" }, "Username")
            input(attrs: attributes! {
                id="register-username" name="username" required=(true)
                minlength="2" maxlength="32" autocomplete="username"
            })

            label(attrs: attributes! { for="register-email" }, "Email")
            input(attrs: attributes! {
                id="register-email" name="email" type="email" required=(true)
                autocomplete="email"
            })

            label(attrs: attributes! { for="register-password" }, "Password")
            input(attrs: attributes! {
                id="register-password" name="password" type="password" required=(true)
                minlength=(MIN_PASSWORD.to_string()) maxlength=(MAX_PASSWORD.to_string())
                autocomplete="new-password"
            })
            <p class="text-xs text-muted-foreground">(format!("At least {MIN_PASSWORD} characters."))</p>

            <div>
                button(attrs: attributes! { type="submit" }, "Create account")
            </div>
        </form>
    }
}

#[derive(serde::Deserialize)]
struct NewUser {
    username: String,
    email: String,
    password: String,
}

#[route(POST)]
async fn create_account(cx: &Cx, Form(form): Form<NewUser>) -> Result<SeeOther> {
    let username = form.username.trim();
    let email = form.email.trim();

    if !(2..=32).contains(&username.chars().count()) {
        return Ok(see_other("/register?error=username"));
    }
    // deliberately shallow: the only authority on deliverability is sending mail
    if !email.contains('@') || email.len() > 254 {
        return Ok(see_other("/register?error=email"));
    }
    if !(MIN_PASSWORD..=MAX_PASSWORD).contains(&form.password.chars().count()) {
        return Ok(see_other("/register?error=password"));
    }

    let Ok(password_hash) = hash_password(&form.password) else {
        return Ok(see_other("/register?error=password"));
    };

    let pool: &PgPool = app_context(cx);
    let user = match users::create(pool, username, email, &password_hash).await {
        Ok(user) => user,
        Err(CreateError::Taken) => return Ok(see_other("/register?error=taken")),
        Err(CreateError::Database(error)) => return Err(error.into()),
    };

    log_in(cx, user.id).await?;
    Ok(see_other("/"))
}
