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
    /// 1, -1, or 0 for a visitor who has not voted or is not signed in
    pub my_vote: i16,
}

impl Article {
    pub fn cursor(&self) -> Cursor {
        Cursor {
            score: self.score,
            id: self.id,
        }
    }
}

/// a row's position in the ranked ordering, carried in the url so a page is
/// bookmarkable and the back button is the previous page
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub score: f64,
    pub id: i64,
}

impl Cursor {
    pub fn parse(raw: &str) -> Option<Self> {
        let (score, id) = raw.rsplit_once('_')?;
        Some(Self {
            score: score.parse().ok()?,
            id: id.parse().ok()?,
        })
    }
}

impl std::fmt::Display for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}_{}", self.score, self.id)
    }
}

// written out rather than composed: sqlx only accepts literal sql, which is
// what keeps a bound value from becoming part of the query. the viewer's vote
// is a join, not a query per row
pub async fn list(
    pool: &PgPool,
    tag: Option<&str>,
    viewer: Option<i64>,
    after: Option<Cursor>,
    limit: i64,
) -> Result<Vec<Article>, sqlx::Error> {
    // the row comparison walks articles_ranked, which is total, so no row can
    // be skipped or served twice
    sqlx::query_as::<_, Article>(
        "select a.id, a.title, a.url, a.body, a.tags, a.score, a.comment_count, a.published_at,
                coalesce(u.username::text, s.name, 'unknown') as author,
                coalesce(v.value, 0)::smallint as my_vote
         from articles a
         left join users u on u.id = a.submitted_by
         left join sources s on s.id = a.source_id
         left join votes v on v.article_id = a.id and v.user_id = $2::bigint
         where a.status = 'published'
           and ($1::text is null or $1 = any(a.tags))
           and ($3::double precision is null or (a.score, a.id) < ($3, $4::bigint))
         order by a.score desc, a.id desc
         limit $5",
    )
    .bind(tag)
    .bind(viewer)
    .bind(after.map(|cursor| cursor.score))
    .bind(after.map(|cursor| cursor.id))
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// its own query because sqlx takes literal sql and the order clause differs.
/// tags are matched separately: `array_to_string` is stable, not immutable, so
/// they cannot join the generated `search_vector`. a tag-only match ranks 0.
pub async fn search(
    pool: &PgPool,
    tag: Option<&str>,
    needle: &str,
    viewer: Option<i64>,
    limit: i64,
) -> Result<Vec<Article>, sqlx::Error> {
    sqlx::query_as::<_, Article>(
        "select a.id, a.title, a.url, a.body, a.tags, a.score, a.comment_count, a.published_at,
                coalesce(u.username::text, s.name, 'unknown') as author,
                coalesce(v.value, 0)::smallint as my_vote
         from articles a
         left join users u on u.id = a.submitted_by
         left join sources s on s.id = a.source_id
         left join votes v on v.article_id = a.id and v.user_id = $3::bigint
         where a.status = 'published'
           and ($1::text is null or $1 = any(a.tags))
           and (a.search_vector @@ websearch_to_tsquery('english', $2)
                or a.tags && string_to_array(lower($2), ' '))
         order by ts_rank_cd(a.search_vector, websearch_to_tsquery('english', $2)) desc,
                  a.score desc, a.id desc
         limit $4",
    )
    .bind(tag)
    .bind(needle)
    .bind(viewer)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get(
    pool: &PgPool,
    id: i64,
    viewer: Option<i64>,
) -> Result<Option<Article>, sqlx::Error> {
    sqlx::query_as::<_, Article>(
        "select a.id, a.title, a.url, a.body, a.tags, a.score, a.comment_count, a.published_at,
                coalesce(u.username::text, s.name, 'unknown') as author,
                coalesce(v.value, 0)::smallint as my_vote
         from articles a
         left join users u on u.id = a.submitted_by
         left join sources s on s.id = a.source_id
         left join votes v on v.article_id = a.id and v.user_id = $2::bigint
         where a.status = 'published' and a.id = $1",
    )
    .bind(id)
    .bind(viewer)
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

    // the submitter's upvote is a real row, so unvoting it has something to
    // subtract from
    let mut tx = pool.begin().await?;

    let id = sqlx::query_scalar::<_, i64>(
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
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("insert into votes (user_id, article_id, value) values ($1, $2, 1)")
        .bind(submitted_by)
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(id)
}

/// one entry from a feed, already sanitized and ready to become a row
pub struct Incoming {
    pub title: String,
    pub url: String,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub published_at: OffsetDateTime,
}

/// `Ok(false)` when the article is already on the board. dedup is the partial
/// unique index on `canonical_url`, so a second source for the same link is a
/// no-op rather than an error the worker has to classify
pub async fn insert_ingested(
    pool: &PgPool,
    source_id: i64,
    item: &Incoming,
) -> Result<bool, sqlx::Error> {
    let id = sqlx::query_scalar::<_, i64>(
        "insert into articles
             (title, slug, url, canonical_url, summary, source_id, tags, published_at)
         values ($1, $2, $3, $3, $4, $5, $6, $7)
         on conflict (canonical_url) where canonical_url is not null do nothing
         returning id",
    )
    .bind(&item.title)
    .bind(slug(&item.title))
    .bind(&item.url)
    .bind(item.summary.as_deref())
    .bind(source_id)
    .bind(&item.tags)
    .bind(item.published_at)
    .fetch_optional(pool)
    .await?;

    Ok(id.is_some())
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

/// the id resolves the row, so the slug only needs to be readable and unique
fn slug(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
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
    use super::{Cursor, slug};

    #[test]
    fn cursors_round_trip_through_the_url() {
        for cursor in [
            Cursor { score: 7.0, id: 12 },
            Cursor { score: -3.5, id: 1 },
            Cursor {
                score: 0.0,
                id: 9_000,
            },
        ] {
            assert_eq!(Cursor::parse(&cursor.to_string()), Some(cursor));
        }
    }

    #[test]
    fn a_malformed_cursor_is_no_cursor() {
        for raw in ["", "_", "12", "abc_1", "1_abc", "1_2_3x"] {
            assert_eq!(Cursor::parse(raw), None, "should reject {raw:?}");
        }
    }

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
