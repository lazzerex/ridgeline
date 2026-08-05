use sqlx::postgres::PgPool;
use time::OffsetDateTime;

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub role: String,
}

impl User {
    pub fn is_moderator(&self) -> bool {
        self.role == "moderator" || self.role == "admin"
    }
}

/// Distinguishes a taken username or email from a real failure, so the caller
/// can show a form error instead of a 500.
pub enum CreateError {
    Taken,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for CreateError {
    fn from(error: sqlx::Error) -> Self {
        match &error {
            sqlx::Error::Database(db) if db.is_unique_violation() => Self::Taken,
            _ => Self::Database(error),
        }
    }
}

pub async fn create(
    pool: &PgPool,
    username: &str,
    email: &str,
    password_hash: &str,
) -> Result<User, CreateError> {
    let row = sqlx::query!(
        r#"
        insert into users (username, email, password_hash)
        values ($1::text::citext, $2::text::citext, $3)
        returning id, username::text as "username!", role
        "#,
        username,
        email,
        password_hash,
    )
    .fetch_one(pool)
    .await?;

    Ok(User {
        id: row.id,
        username: row.username,
        role: row.role,
    })
}

/// Returns the stored hash alongside the user so the caller can verify a
/// password without a second query.
pub async fn find_for_login(
    pool: &PgPool,
    identifier: &str,
) -> Result<Option<(User, String)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        select id, username::text as "username!", role, password_hash
        from users
        where username = $1::text::citext or email = $1::text::citext
        "#,
        identifier,
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|row| {
        (
            User {
                id: row.id,
                username: row.username,
                role: row.role,
            },
            row.password_hash,
        )
    }))
}

pub async fn insert_session(
    pool: &PgPool,
    token_hash: &[u8],
    user_id: i64,
    expires_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "insert into sessions (token_hash, user_id, expires_at) values ($1, $2, $3)",
        token_hash,
        user_id,
        expires_at,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// An expired record is treated as absent, so a stale token cannot authenticate
/// even if the row survives.
pub async fn find_by_session(
    pool: &PgPool,
    token_hash: &[u8],
) -> Result<Option<User>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        select u.id, u.username::text as "username!", u.role
        from sessions s
        join users u on u.id = s.user_id
        where s.token_hash = $1 and s.expires_at > now()
        "#,
        token_hash,
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|row| User {
        id: row.id,
        username: row.username,
        role: row.role,
    }))
}

pub async fn delete_session(pool: &PgPool, token_hash: &[u8]) -> Result<(), sqlx::Error> {
    sqlx::query!("delete from sessions where token_hash = $1", token_hash)
        .execute(pool)
        .await?;
    Ok(())
}
