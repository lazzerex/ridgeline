use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use topcoat::{
    Result,
    context::{Cx, app_context},
    session,
};

use crate::repo::users::{self, User};

pub const MIN_PASSWORD: usize = 12;
pub const MAX_PASSWORD: usize = 256;

pub fn hash_password(password: &str) -> std::result::Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// The user the request's session token authenticates, if any.
///
/// Not memoized: `#[memoize]` requires a sync function, and this has to await
/// the database. Pages that need it more than once should bind it to a local.
pub async fn current_user(cx: &Cx) -> Result<Option<User>> {
    let Some(hash) = session::token_hash(cx).await? else {
        return Ok(None);
    };
    let pool: &PgPool = app_context(cx);
    Ok(users::find_by_session(pool, hash.as_slice()).await?)
}

/// Issues a fresh token and records it. `session::start` never reuses a
/// presented token, which is what closes session fixation.
pub async fn log_in(cx: &Cx, user_id: i64) -> Result<()> {
    let started = session::start(cx).await?;
    let pool: &PgPool = app_context(cx);
    users::insert_session(
        pool,
        started.token_hash.as_slice(),
        user_id,
        OffsetDateTime::from(started.expires_at),
    )
    .await?;
    Ok(())
}

pub async fn log_out(cx: &Cx) -> Result<()> {
    if let Some(hash) = session::stop(cx).await? {
        let pool: &PgPool = app_context(cx);
        users::delete_session(pool, hash.as_slice()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{hash_password, verify_password};

    #[test]
    fn round_trips_a_password() {
        let hash = hash_password("correct horse battery staple").unwrap();
        assert!(verify_password("correct horse battery staple", &hash));
        assert!(!verify_password("wrong horse battery staple", &hash));
    }

    #[test]
    fn stores_argon2id_not_the_password() {
        let hash = hash_password("hunter2hunter2").unwrap();
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(!hash.contains("hunter2"));
    }

    #[test]
    fn salts_so_equal_passwords_differ() {
        let a = hash_password("same password here").unwrap();
        let b = hash_password("same password here").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn rejects_a_malformed_stored_hash() {
        assert!(!verify_password("anything", "not-a-hash"));
        assert!(!verify_password("anything", ""));
    }
}
