use sqlx::postgres::PgPool;
use time::OffsetDateTime;

#[derive(Clone, Debug)]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub url: Option<String>,
    pub body: Option<String>,
    pub author: String,
    pub tags: Vec<String>,
    pub score: f64,
    pub comment_count: i32,
    pub published_at: OffsetDateTime,
}

// author is the submitter's username, falling back to the feed name for
// aggregated rows and a placeholder when neither survives a deletion
pub async fn list(
    pool: &PgPool,
    tag: Option<&str>,
    search: Option<&str>,
) -> Result<Vec<Article>, sqlx::Error> {
    sqlx::query_as!(
        Article,
        r#"
        select a.id, a.title, a.url, a.body, a.tags as "tags!", a.score,
               a.comment_count, a.published_at,
               coalesce(u.username::text, s.name, 'unknown') as "author!"
        from articles a
        left join users u on u.id = a.submitted_by
        left join sources s on s.id = a.source_id
        where a.status = 'published'
          and ($1::text is null or $1 = any(a.tags))
          and ($2::text is null or a.search_vector @@ websearch_to_tsquery('english', $2))
        order by a.score desc, a.id desc
        "#,
        tag,
        search,
    )
    .fetch_all(pool)
    .await
}

pub async fn get(pool: &PgPool, id: i64) -> Result<Option<Article>, sqlx::Error> {
    sqlx::query_as!(
        Article,
        r#"
        select a.id, a.title, a.url, a.body, a.tags as "tags!", a.score,
               a.comment_count, a.published_at,
               coalesce(u.username::text, s.name, 'unknown') as "author!"
        from articles a
        left join users u on u.id = a.submitted_by
        left join sources s on s.id = a.source_id
        where a.id = $1 and a.status = 'published'
        "#,
        id,
    )
    .fetch_optional(pool)
    .await
}

pub async fn create(
    pool: &PgPool,
    title: &str,
    url: Option<&str>,
    body: Option<&str>,
    submitted_by: i64,
) -> Result<i64, sqlx::Error> {
    let tags: Vec<String> = if url.is_none() {
        vec!["ask".to_owned()]
    } else {
        Vec::new()
    };

    let row = sqlx::query!(
        r#"
        insert into articles (title, slug, url, canonical_url, body, submitted_by, tags, score, vote_count)
        values ($1, $2, $3, $3, $4, $5, $6, 1, 1)
        returning id
        "#,
        title,
        slug(title),
        url,
        body,
        submitted_by,
        &tags,
    )
    .fetch_one(pool)
    .await?;

    Ok(row.id)
}

/// Stopgap until 1.5 makes `votes` the source of truth: the cookie store still
/// decides who may vote, this only moves the counter into the database.
pub async fn increment_score(pool: &PgPool, id: i64) -> Result<f64, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        update articles set score = score + 1, vote_count = vote_count + 1
        where id = $1 and status = 'published'
        returning score
        "#,
        id,
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map_or(0.0, |row| row.score))
}

pub async fn tags(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        select distinct unnest(tags) as "tag!"
        from articles where status = 'published'
        order by 1
        "#
    )
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(|row| row.tag).collect())
}

pub async fn totals(pool: &PgPool) -> Result<(i64, i64), sqlx::Error> {
    let row = sqlx::query!(
        r#"
        select
            (select count(*) from articles where status = 'published') as "articles!",
            (select count(*) from comments) as "comments!"
        "#
    )
    .fetch_one(pool)
    .await?;

    Ok((row.articles, row.comments))
}

/// Slugs only need to be unique and readable; the id in the URL is what
/// actually resolves the row, so a timestamp suffix is enough to avoid clashes.
fn slug(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("-");

    let suffix = OffsetDateTime::now_utc().unix_timestamp();
    if stem.is_empty() {
        format!("post-{suffix}")
    } else {
        format!("{stem}-{suffix}")
    }
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn slugs_are_readable_and_bounded() {
        let s = slug("Show RL: I built this link board with Topcoat!");
        assert!(s.starts_with("show-rl-i-built-this-link-board"), "{s}");
        assert!(!s.contains("--"), "{s}");
    }

    #[test]
    fn slugs_survive_a_title_with_no_ascii() {
        assert!(slug("").starts_with("post-"));
        assert!(slug("....").starts_with("post-"));
    }
}
