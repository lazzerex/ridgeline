pub mod articles;
pub mod comments;
pub mod users;

#[cfg(test)]
mod tests;

use sqlx::postgres::PgPool;

/// Shallow liveness probe: proves the pool can still reach the database.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query_scalar::<_, i32>("select 1").fetch_one(pool).await?;
    Ok(())
}
