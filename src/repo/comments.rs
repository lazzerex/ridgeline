use sqlx::{FromRow, postgres::PgPool};
use time::OffsetDateTime;

#[derive(Clone, Debug, FromRow)]
pub struct Comment {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub author: String,
    pub body: String,
    pub created_at: OffsetDateTime,
}

pub async fn for_article(pool: &PgPool, article_id: i64) -> Result<Vec<Comment>, sqlx::Error> {
    sqlx::query_as::<_, Comment>(
        "select c.id, c.parent_id, c.body, c.created_at,
                coalesce(u.username::text, '[deleted]') as author
         from comments c
         left join users u on u.id = c.user_id
         where c.article_id = $1
         order by c.created_at",
    )
    .bind(article_id)
    .fetch_all(pool)
    .await
}

/// Keeps `articles.comment_count` correct in the same transaction as the
/// insert, so the front page never has to count rows per article.
pub async fn create(
    pool: &PgPool,
    article_id: i64,
    user_id: i64,
    parent_id: Option<i64>,
    body: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        "insert into comments (article_id, user_id, parent_id, body) values ($1, $2, $3, $4)",
    )
    .bind(article_id)
    .bind(user_id)
    .bind(parent_id)
    .bind(body)
    .execute(&mut *tx)
    .await?;

    sqlx::query("update articles set comment_count = comment_count + 1 where id = $1")
        .bind(article_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await
}
