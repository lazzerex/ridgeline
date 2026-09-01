use sqlx::{FromRow, postgres::PgPool};

#[derive(Clone, Debug, FromRow)]
pub struct Source {
    pub id: i64,
    pub name: String,
    pub rss_url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// enabled feeds whose interval has elapsed, oldest first
pub async fn due(pool: &PgPool) -> Result<Vec<Source>, sqlx::Error> {
    sqlx::query_as::<_, Source>(
        "select id, name, rss_url, etag, last_modified
         from sources
         where enabled
           and rss_url is not null
           and (last_fetched is null or last_fetched < now() - fetch_every)
         order by last_fetched nulls first, id",
    )
    .fetch_all(pool)
    .await
}

/// a 304 carries no validators, so the stored ones are kept rather than cleared
pub async fn mark_fetched(
    pool: &PgPool,
    id: i64,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update sources
         set last_fetched = now(),
             etag = coalesce($2, etag),
             last_modified = coalesce($3, last_modified)
         where id = $1",
    )
    .bind(id)
    .bind(etag)
    .bind(last_modified)
    .execute(pool)
    .await?;
    Ok(())
}
