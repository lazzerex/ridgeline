pub mod articles;
pub mod comments;
pub mod sources;
pub mod users;
pub mod votes;

#[cfg(test)]
mod tests;

use sqlx::postgres::PgPool;

pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query_scalar::<_, i32>("select 1")
        .fetch_one(pool)
        .await?;
    Ok(())
}
