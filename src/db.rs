use std::time::Duration;

use sqlx::postgres::{PgPool, PgPoolOptions};

/// Neon's pooled endpoint sits behind pgbouncer, so a large client-side pool
/// buys nothing and a serverless instance that suspends will drop idle
/// connections out from under us.
pub async fn connect() -> Result<PgPool, sqlx::Error> {
    let url = std::env::var("DATABASE_URL")
        .map_err(|_| sqlx::Error::Configuration("DATABASE_URL is not set".into()))?;

    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        .idle_timeout(Duration::from_secs(60))
        .test_before_acquire(true)
        .connect(&url)
        .await
}
