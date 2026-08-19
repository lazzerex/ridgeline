use sqlx::postgres::PgPool;

/// `value` is 1 or -1; casting the same value again clears the vote. Returns
/// the article's score afterwards, or `None` if there is no such article.
///
/// The article row is locked first, so the recomputed total below cannot read
/// a votes snapshot that another voter has already moved past. The total is
/// summed from the rows rather than adjusted by a delta, so the stored score
/// can never drift away from the votes behind it.
pub async fn cast(
    pool: &PgPool,
    user_id: i64,
    article_id: i64,
    value: i16,
) -> Result<Option<f64>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_scalar::<_, i64>(
        "select id from articles where id = $1 and status = 'published' for update",
    )
    .bind(article_id)
    .fetch_optional(&mut *tx)
    .await?;

    if locked.is_none() {
        return Ok(None);
    }

    let existing = sqlx::query_scalar::<_, i16>(
        "select value from votes where user_id = $1 and article_id = $2",
    )
    .bind(user_id)
    .bind(article_id)
    .fetch_optional(&mut *tx)
    .await?;

    if existing == Some(value) {
        sqlx::query("delete from votes where user_id = $1 and article_id = $2")
            .bind(user_id)
            .bind(article_id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "insert into votes (user_id, article_id, value) values ($1, $2, $3)
             on conflict (user_id, article_id) do update set value = excluded.value",
        )
        .bind(user_id)
        .bind(article_id)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }

    let score = sqlx::query_scalar::<_, f64>(
        "update articles a
         set score = t.score, vote_count = t.vote_count
         from (
             select coalesce(sum(value), 0)::double precision as score,
                    count(*)::int as vote_count
             from votes where article_id = $1
         ) t
         where a.id = $1
         returning a.score",
    )
    .bind(article_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(score))
}
