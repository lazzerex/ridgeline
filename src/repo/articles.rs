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

/// the position of one row in the ranked ordering, carried in the url so a
/// page is bookmarkable and the browser's back button is the previous page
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
// what keeps a bound value from becoming part of the query.
//
// the viewer's own vote arrives as a join rather than a query per row, so the
// front page still costs one round trip however many items it renders
pub async fn list(
    pool: &PgPool,
    tag: Option<&str>,
    viewer: Option<i64>,
    after: Option<Cursor>,
    limit: i64,
) -> Result<Vec<Article>, sqlx::Error> {
    // the row comparison walks articles_ranked, which is (score desc, id desc)
    // and total, so no row can be skipped or served twice within one ordering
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

/// Ranked by relevance rather than by score, which is why this is its own
/// query: sqlx takes literal SQL only, so an order clause cannot be swapped in.
///
/// Tags are matched separately from the text. `array_to_string` is stable
/// rather than immutable, so tags cannot live in the generated `search_vector`;
/// the array overlap below reads the GIN index on the column instead. A row
/// that matches only on a tag ranks 0 and falls through to the score tiebreak.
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

    // the submitter's own upvote is a real row, not a score of 1 with nothing
    // behind it, so unvoting it later subtracts from something that exists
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
    use super::{Cursor, slug};

    #[test]
    fn cursors_round_trip_through_the_url() {
        for cursor in [
            Cursor { score: 7.0, id: 12 },
            Cursor { score: -3.5, id: 1 },
            Cursor { score: 0.0, id: 9_000 },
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
