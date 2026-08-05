use sqlx::{FromRow, postgres::PgPool};
use time::OffsetDateTime;

#[derive(Clone, Debug, FromRow)]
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
// aggregated rows and a placeholder when neither survives a deletion.
// both queries are written out rather than composed: sqlx only accepts literal
// sql, which is what keeps a bound value from ever becoming part of the query.
pub async fn list(
    pool: &PgPool,
    tag: Option<&str>,
    search: Option<&str>,
) -> Result<Vec<Article>, sqlx::Error> {
    sqlx::query_as::<_, Article>(
        "select a.id, a.title, a.url, a.body, a.tags, a.score, a.comment_count, a.published_at,
                coalesce(u.username::text, s.name, 'unknown') as author
         from articles a
         left join users u on u.id = a.submitted_by
         left join sources s on s.id = a.source_id
         where a.status = 'published'
           and ($1::text is null or $1 = any(a.tags))
           and ($2::text is null or a.search_vector @@ websearch_to_tsquery('english', $2))
         order by a.score desc, a.id desc",
    )
    .bind(tag)
    .bind(search)
    .fetch_all(pool)
    .await
}

pub async fn get(pool: &PgPool, id: i64) -> Result<Option<Article>, sqlx::Error> {
    sqlx::query_as::<_, Article>(
        "select a.id, a.title, a.url, a.body, a.tags, a.score, a.comment_count, a.published_at,
                coalesce(u.username::text, s.name, 'unknown') as author
         from articles a
         left join users u on u.id = a.submitted_by
         left join sources s on s.id = a.source_id
         where a.status = 'published' and a.id = $1",
    )
    .bind(id)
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

    sqlx::query_scalar::<_, i64>(
        "insert into articles
             (title, slug, url, canonical_url, body, submitted_by, tags, score, vote_count)
         values ($1, $2, $3, $3, $4, $5, $6, 1, 1)
         returning id",
    )
    .bind(title)
    .bind(slug(title))
    .bind(url)
    .bind(body)
    .bind(submitted_by)
    .bind(&tags)
    .fetch_one(pool)
    .await
}

/// Stopgap until 1.5 makes `votes` the source of truth: the cookie store still
/// decides who may vote, this only moves the counter into the database.
pub async fn increment_score(pool: &PgPool, id: i64) -> Result<f64, sqlx::Error> {
    let score = sqlx::query_scalar::<_, f64>(
        "update articles set score = score + 1, vote_count = vote_count + 1
         where id = $1 and status = 'published'
         returning score",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(score.unwrap_or(0.0))
}

pub async fn tags(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "select distinct unnest(tags) from articles where status = 'published' order by 1",
    )
    .fetch_all(pool)
    .await
}

pub async fn totals(pool: &PgPool) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as::<_, (i64, i64)>(
        "select
             (select count(*) from articles where status = 'published'),
             (select count(*) from comments)",
    )
    .fetch_one(pool)
    .await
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
