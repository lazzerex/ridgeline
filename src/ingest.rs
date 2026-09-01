mod rss;

use std::time::Duration;

use sqlx::postgres::PgPool;

use crate::repo::{articles, sources};

/// how often the worker looks for a source that is due; each source's own
/// `fetch_every` decides whether it is actually fetched
const TICK: Duration = Duration::from_secs(600);

/// runs forever alongside the server. one failing feed must not end a run, so
/// every source is handled on its own and only logged
pub async fn worker(pool: PgPool) {
    let agent = rss::agent();
    let mut ticker = tokio::time::interval(TICK);

    loop {
        ticker.tick().await;
        run(&pool, &agent).await;
    }
}

async fn run(pool: &PgPool, agent: &ureq::Agent) {
    let due = match sources::due(pool).await {
        Ok(due) => due,
        Err(error) => {
            eprintln!("ingest: could not read sources: {error}");
            return;
        }
    };

    for source in due {
        let name = source.name.clone();
        let id = source.id;

        // ureq blocks, so the fetch cannot run on a runtime worker thread
        let fetched = {
            let agent = agent.clone();
            tokio::task::spawn_blocking(move || rss::fetch(&agent, &source)).await
        };

        let fetched = match fetched {
            Ok(Ok(fetched)) => fetched,
            Ok(Err(error)) => {
                eprintln!("ingest {name}: fetch failed: {error}");
                continue;
            }
            Err(error) => {
                eprintln!("ingest {name}: fetch panicked: {error}");
                continue;
            }
        };

        let items = match fetched {
            rss::Fetched::Unchanged => {
                println!("ingest {name}: not modified");
                mark(pool, id, &name, None, None).await;
                continue;
            }
            rss::Fetched::Feed {
                items,
                etag,
                last_modified,
            } => {
                mark(pool, id, &name, etag.as_deref(), last_modified.as_deref()).await;
                items
            }
        };

        let mut inserted = 0;
        let mut skipped = 0;
        for item in &items {
            match articles::insert_ingested(pool, id, item).await {
                Ok(true) => inserted += 1,
                Ok(false) => skipped += 1,
                Err(error) => {
                    skipped += 1;
                    eprintln!("ingest {name}: {:?} rejected: {error}", item.title);
                }
            }
        }

        println!(
            "ingest {name}: fetched={} inserted={inserted} skipped={skipped}",
            items.len()
        );
    }
}

/// the timestamp advances even when nothing was inserted, or a dead feed is
/// retried on every tick
async fn mark(pool: &PgPool, id: i64, name: &str, etag: Option<&str>, last_modified: Option<&str>) {
    if let Err(error) = sources::mark_fetched(pool, id, etag, last_modified).await {
        eprintln!("ingest {name}: could not record the fetch: {error}");
    }
}
