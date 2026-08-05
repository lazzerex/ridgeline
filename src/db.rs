use std::time::Duration;

use sqlx::postgres::{PgPool, PgPoolOptions};

/// small pool, and tested on acquire because auto-suspend drops idle connections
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
