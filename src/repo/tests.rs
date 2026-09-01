//! Queries are checked at runtime, so these are what catch a renamed column or
//! a wrong bind type. Skips when DATABASE_URL is absent.

use sqlx::postgres::{PgPool, PgPoolOptions};
use time::{Duration, OffsetDateTime};

use super::{articles, comments, sources, users, votes};

async fn pool() -> Option<PgPool> {
    let _ = dotenvy::dotenv();
    let url = std::env::var("DATABASE_URL").ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .ok()?;

    // ci starts from an empty database. an applied migration is a no-op and
    // sqlx holds an advisory lock, so tests racing here is safe
    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("migrations must apply to the test database");

    Some(pool)
}

macro_rules! pool_or_skip {
    () => {
        match pool().await {
            Some(pool) => pool,
            None => {
                eprintln!("skipped: DATABASE_URL is not set or unreachable");
                return;
            }
        }
    };
}

/// unique per test, so repeated runs cannot collide on the unique indexes
fn tag_for(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = OffsetDateTime::now_utc().unix_timestamp_nanos();
    format!("{prefix}{nanos}{}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

async fn seed_user(pool: &PgPool, prefix: &str) -> users::User {
    let name = tag_for(prefix);
    match users::create(pool, &name, &format!("{name}@test.invalid"), "hash").await {
        Ok(user) => user,
        Err(users::CreateError::Taken) => panic!("generated name collided: {name}"),
        Err(users::CreateError::Database(error)) => panic!("insert user: {error}"),
    }
}

async fn drop_user(pool: &PgPool, id: i64) {
    sqlx::query("delete from users where id = $1")
        .bind(id)
        .execute(pool)
        .await
        .ok();
}

#[tokio::test]
async fn article_queries_round_trip() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "art").await;
    let tag = tag_for("tag");

    let id = articles::create(
        &pool,
        "Integration test article",
        None,
        Some("body"),
        user.id,
    )
    .await
    .expect("create article");
    sqlx::query("update articles set tags = array[$1] where id = $2")
        .bind(&tag)
        .bind(id)
        .execute(&pool)
        .await
        .expect("set tag");

    // exercises both LEFT JOINs and the coalesced author column
    let fetched = articles::get(&pool, id, None)
        .await
        .expect("get")
        .expect("row present");
    assert_eq!(fetched.id, id);
    assert!(
        !fetched.author.is_empty(),
        "author must never decode as null"
    );
    assert_eq!(fetched.author, user.username);
    assert_eq!(
        fetched.my_vote, 0,
        "an anonymous reader has no vote of their own"
    );

    let listed = articles::list(&pool, Some(&tag), None, None, 10)
        .await
        .expect("list by tag");
    assert_eq!(listed.len(), 1, "tag filter should match exactly this row");

    let found = articles::search(&pool, None, "Integration", None, 10)
        .await
        .expect("search");
    assert!(
        found.iter().any(|a| a.id == id),
        "full-text search should find it"
    );

    // tags are matched outside the search_vector, so they break silently
    let by_tag = articles::search(&pool, None, &tag, None, 10)
        .await
        .expect("search by tag");
    assert!(
        by_tag.iter().any(|a| a.id == id),
        "a tag must be searchable as a word"
    );

    let (total_articles, total_comments) = articles::totals(&pool).await.expect("totals");
    assert!(total_articles > 0);
    assert!(total_comments >= 0);

    assert!(articles::tags(&pool).await.expect("tags").contains(&tag));

    sqlx::query("delete from articles where id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .ok();
    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn keyset_pages_neither_skip_nor_repeat_a_row() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "pag").await;
    let tag = tag_for("page");

    // every row on the same score, so the id tail is what makes the order total
    let mut created = Vec::new();
    for title in ["Page one", "Page two", "Page three"] {
        let id = articles::create(&pool, title, None, Some("body"), user.id)
            .await
            .expect("create article");
        sqlx::query("update articles set tags = array[$1], score = 5 where id = $2")
            .bind(&tag)
            .bind(id)
            .execute(&pool)
            .await
            .expect("set tag and score");
        created.push(id);
    }

    let first = articles::list(&pool, Some(&tag), None, None, 2)
        .await
        .expect("first page");
    assert_eq!(first.len(), 2, "the limit must bound the query");

    let second = articles::list(&pool, Some(&tag), None, Some(first[1].cursor()), 2)
        .await
        .expect("second page");
    assert_eq!(second.len(), 1);

    let mut walked: Vec<i64> = first.iter().chain(&second).map(|item| item.id).collect();
    walked.sort_unstable();
    created.sort_unstable();
    assert_eq!(
        walked, created,
        "the walk must cover every row exactly once"
    );

    let past_the_end = articles::list(&pool, Some(&tag), None, Some(second[0].cursor()), 2)
        .await
        .expect("past the end");
    assert!(past_the_end.is_empty());

    for id in created {
        sqlx::query("delete from articles where id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .ok();
    }
    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn a_second_vote_from_the_same_user_changes_nothing() {
    let pool = pool_or_skip!();
    let author = seed_user(&pool, "vau").await;
    let voter = seed_user(&pool, "vtr").await;
    let article = articles::create(&pool, "Vote host", None, Some("body"), author.id)
        .await
        .expect("create article");

    // the submitter's own upvote is a row, so the article opens on 1
    let opening = articles::get(&pool, article, Some(author.id))
        .await
        .expect("get")
        .expect("present");
    assert_eq!(opening.score, 1.0);
    assert_eq!(
        opening.my_vote, 1,
        "the submitter's vote must read back as theirs"
    );

    let first = votes::cast(&pool, voter.id, article, 1)
        .await
        .expect("vote")
        .expect("live");
    assert_eq!(first, 2.0);

    // same direction again clears it rather than counting twice
    let toggled = votes::cast(&pool, voter.id, article, 1)
        .await
        .expect("vote")
        .expect("live");
    assert_eq!(toggled, 1.0);

    let down = votes::cast(&pool, voter.id, article, -1)
        .await
        .expect("vote")
        .expect("live");
    assert_eq!(down, 0.0);

    let stored = articles::get(&pool, article, Some(voter.id))
        .await
        .expect("get")
        .expect("present");
    assert_eq!(
        stored.score, 0.0,
        "the stored score must match the rows behind it"
    );
    assert_eq!(stored.my_vote, -1);
    assert_eq!(
        articles::get(&pool, article, None)
            .await
            .expect("get")
            .expect("present")
            .my_vote,
        0,
        "another visitor must not inherit this voter's state"
    );

    sqlx::query("delete from articles where id = $1")
        .bind(article)
        .execute(&pool)
        .await
        .ok();
    drop_user(&pool, voter.id).await;
    drop_user(&pool, author.id).await;
}

#[tokio::test]
async fn voting_on_a_missing_article_is_not_an_error() {
    let pool = pool_or_skip!();
    let voter = seed_user(&pool, "vmi").await;

    let cast = votes::cast(&pool, voter.id, -1, 1)
        .await
        .expect("no row is not a failure");
    assert!(cast.is_none());

    drop_user(&pool, voter.id).await;
}

#[tokio::test]
async fn comment_insert_keeps_the_count_in_step() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "cmt").await;
    let article = articles::create(&pool, "Comment host", None, Some("body"), user.id)
        .await
        .expect("create article");

    comments::create(&pool, article, user.id, None, "a comment")
        .await
        .expect("create comment");

    let listed = comments::for_article(&pool, article).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].body, "a comment");
    assert!(listed[0].parent_id.is_none());
    assert_eq!(listed[0].author, user.username);

    let stored = articles::get(&pool, article, None)
        .await
        .expect("get")
        .expect("present");
    assert_eq!(
        stored.comment_count, 1,
        "the transaction must bump comment_count"
    );

    sqlx::query("delete from articles where id = $1")
        .bind(article)
        .execute(&pool)
        .await
        .ok();
    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn user_lookup_is_case_insensitive_on_both_columns() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "usr").await;
    let email = format!("{}@test.invalid", user.username);

    for identifier in [user.username.to_uppercase(), email] {
        let found = users::find_for_login(&pool, &identifier)
            .await
            .expect("find")
            .expect("row present");
        assert_eq!(found.0.id, user.id, "lookup by {identifier}");
        assert_eq!(found.1, "hash");
    }

    assert_eq!(user.role, "member", "new accounts must not be privileged");
    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn a_duplicate_username_reports_taken_rather_than_failing() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "dup").await;

    let again = users::create(&pool, &user.username, "other@test.invalid", "hash").await;
    assert!(
        matches!(again, Err(users::CreateError::Taken)),
        "a unique violation must surface as Taken, not a 500"
    );

    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn session_lifecycle_round_trips() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "ses").await;
    let token = [7u8; 32];

    users::insert_session(
        &pool,
        &token,
        user.id,
        OffsetDateTime::now_utc() + Duration::hours(1),
    )
    .await
    .expect("insert session");

    let resolved = users::find_by_session(&pool, &token)
        .await
        .expect("resolve");
    assert_eq!(resolved.map(|u| u.id), Some(user.id));

    users::delete_session(&pool, &token).await.expect("delete");
    assert!(
        users::find_by_session(&pool, &token)
            .await
            .expect("after delete")
            .is_none(),
        "logout must make the token unusable"
    );

    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn an_expired_session_does_not_authenticate() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "exp").await;
    let token = [9u8; 32];

    users::insert_session(
        &pool,
        &token,
        user.id,
        OffsetDateTime::now_utc() - Duration::hours(1),
    )
    .await
    .expect("insert expired session");

    assert!(
        users::find_by_session(&pool, &token)
            .await
            .expect("lookup")
            .is_none(),
        "an expired row must not authenticate"
    );

    users::delete_session(&pool, &token).await.ok();
    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn ingested_articles_dedup_on_their_canonical_url() {
    let pool = pool_or_skip!();
    let tag = tag_for("ing");
    let url = format!("https://example.invalid/{tag}");

    let source_id = sqlx::query_scalar::<_, i64>(
        "insert into sources (name, homepage, rss_url, fetch_every)
         values ($1, 'https://example.invalid', $2, '30 minutes')
         returning id",
    )
    .bind(&tag)
    .bind(format!("{url}/feed.xml"))
    .fetch_one(&pool)
    .await
    .expect("insert source");

    let item = articles::Incoming {
        title: format!("Ingested {tag}"),
        url: url.clone(),
        summary: Some("A summary from the publisher.".to_owned()),
        tags: vec![tag.clone()],
        published_at: OffsetDateTime::now_utc() - Duration::hours(3),
    };

    assert!(
        articles::insert_ingested(&pool, source_id, &item)
            .await
            .expect("first insert"),
        "a new link must be inserted"
    );
    assert!(
        !articles::insert_ingested(&pool, source_id, &item)
            .await
            .expect("second insert"),
        "the same link on a later run must be a no-op, not an error"
    );

    // the source join is the author for a row with no submitter
    let listed = articles::list(&pool, Some(&tag), None, None, 10)
        .await
        .expect("list by tag");
    assert_eq!(listed.len(), 1, "the duplicate must not reach the board");
    assert_eq!(listed[0].author, tag);

    sqlx::query("delete from articles where source_id = $1")
        .bind(source_id)
        .execute(&pool)
        .await
        .ok();
    sqlx::query("delete from sources where id = $1")
        .bind(source_id)
        .execute(&pool)
        .await
        .ok();
}

#[tokio::test]
async fn a_source_is_due_until_it_is_marked_fetched() {
    let pool = pool_or_skip!();
    let name = tag_for("src");

    let id = sqlx::query_scalar::<_, i64>(
        "insert into sources (name, homepage, rss_url, fetch_every)
         values ($1, 'https://example.invalid', 'https://example.invalid/feed.xml', '30 minutes')
         returning id",
    )
    .bind(&name)
    .fetch_one(&pool)
    .await
    .expect("insert source");

    let due = sources::due(&pool).await.expect("due");
    let mine = due
        .iter()
        .find(|source| source.id == id)
        .expect("a never-fetched source is due");
    assert!(mine.etag.is_none() && mine.last_modified.is_none());

    sources::mark_fetched(
        &pool,
        id,
        Some("\"abc\""),
        Some("Tue, 01 Sep 2026 09:00:00 GMT"),
    )
    .await
    .expect("mark fetched");
    assert!(
        !sources::due(&pool)
            .await
            .expect("due after")
            .iter()
            .any(|source| source.id == id),
        "the interval has not elapsed, so it must not be fetched again"
    );

    sqlx::query("update sources set enabled = false, last_fetched = null where id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .expect("disable source");
    assert!(
        !sources::due(&pool)
            .await
            .expect("due while disabled")
            .iter()
            .any(|source| source.id == id),
        "a disabled source is never due, however long it has been"
    );
    sqlx::query("update sources set enabled = true where id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .expect("re-enable source");

    // a 304 carries no validators; the stored ones must survive
    sources::mark_fetched(&pool, id, None, None)
        .await
        .expect("mark fetched again");
    let stored = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "select etag, last_modified from sources where id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .expect("read validators");
    assert_eq!(stored.0.as_deref(), Some("\"abc\""));
    assert_eq!(stored.1.as_deref(), Some("Tue, 01 Sep 2026 09:00:00 GMT"));

    sqlx::query("delete from sources where id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .ok();
}
