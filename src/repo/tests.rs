//! Runs every repository query against a real database.
//!
//! Queries are checked at runtime rather than at compile time, so these are
//! what catch a renamed column, a wrong bind type, or a nullability mistake.
//! Without them nothing verifies the SQL until a page 500s.
//!
//! Needs `DATABASE_URL`, and skips with a notice when it is absent so a
//! checkout without database access still runs the rest of the suite.

use sqlx::postgres::{PgPool, PgPoolOptions};
use time::{Duration, OffsetDateTime};

use super::{articles, comments, users};

async fn pool() -> Option<PgPool> {
    let _ = dotenvy::dotenv();
    let url = std::env::var("DATABASE_URL").ok()?;
    PgPoolOptions::new().max_connections(2).connect(&url).await.ok()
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

/// Unique per test so repeated runs cannot collide on the unique indexes.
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
    sqlx::query("delete from users where id = $1").bind(id).execute(pool).await.ok();
}

#[tokio::test]
async fn article_queries_round_trip() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "art").await;
    let tag = tag_for("tag");

    let id = articles::create(&pool, "Integration test article", None, Some("body"), user.id)
        .await
        .expect("create article");
    sqlx::query("update articles set tags = array[$1] where id = $2")
        .bind(&tag)
        .bind(id)
        .execute(&pool)
        .await
        .expect("set tag");

    // exercises both LEFT JOINs and the coalesced author column
    let fetched = articles::get(&pool, id).await.expect("get").expect("row present");
    assert_eq!(fetched.id, id);
    assert!(!fetched.author.is_empty(), "author must never decode as null");
    assert_eq!(fetched.author, user.username);

    let listed = articles::list(&pool, Some(&tag), None).await.expect("list by tag");
    assert_eq!(listed.len(), 1, "tag filter should match exactly this row");

    let found = articles::list(&pool, None, Some("Integration")).await.expect("search");
    assert!(found.iter().any(|a| a.id == id), "full-text search should find it");

    let after = articles::increment_score(&pool, id).await.expect("increment");
    assert!(after > fetched.score, "{after} should exceed {}", fetched.score);

    let (total_articles, total_comments) = articles::totals(&pool).await.expect("totals");
    assert!(total_articles > 0);
    assert!(total_comments >= 0);

    assert!(articles::tags(&pool).await.expect("tags").contains(&tag));

    sqlx::query("delete from articles where id = $1").bind(id).execute(&pool).await.ok();
    drop_user(&pool, user.id).await;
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

    let stored = articles::get(&pool, article).await.expect("get").expect("present");
    assert_eq!(stored.comment_count, 1, "the transaction must bump comment_count");

    sqlx::query("delete from articles where id = $1").bind(article).execute(&pool).await.ok();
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

    users::insert_session(&pool, &token, user.id, OffsetDateTime::now_utc() + Duration::hours(1))
        .await
        .expect("insert session");

    let resolved = users::find_by_session(&pool, &token).await.expect("resolve");
    assert_eq!(resolved.map(|u| u.id), Some(user.id));

    users::delete_session(&pool, &token).await.expect("delete");
    assert!(
        users::find_by_session(&pool, &token).await.expect("after delete").is_none(),
        "logout must make the token unusable"
    );

    drop_user(&pool, user.id).await;
}

#[tokio::test]
async fn an_expired_session_does_not_authenticate() {
    let pool = pool_or_skip!();
    let user = seed_user(&pool, "exp").await;
    let token = [9u8; 32];

    users::insert_session(&pool, &token, user.id, OffsetDateTime::now_utc() - Duration::hours(1))
        .await
        .expect("insert expired session");

    assert!(
        users::find_by_session(&pool, &token).await.expect("lookup").is_none(),
        "an expired row must not authenticate"
    );

    users::delete_session(&pool, &token).await.ok();
    drop_user(&pool, user.id).await;
}
