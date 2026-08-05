mod app;
mod auth;
mod board;
mod components;
mod db;
mod rate_limit;
mod repo;

use topcoat::{
    asset::{AssetBundle, RouterBuilderAssetExt},
    cookie::RouterBuilderCookieExt,
    router::RouterBuilderDiscoverExt,
    session::{RouterBuilderSessionExt, SessionConfig},
};

use board::Board;
use rate_limit::RateLimiter;

#[tokio::main]
async fn main() {
    // reads .env in development; in production the platform sets the real env
    let _ = dotenvy::dotenv();

    let pool = db::connect()
        .await
        .expect("could not reach the database; check DATABASE_URL");
    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("database migrations failed");

    let router = app::router()
        .discover()
        .cookies()
        .sessions(SessionConfig::default())
        .assets(AssetBundle::load().expect(
            "asset bundle not found; run `topcoat asset bundle` after building, or the \
             stylesheet and favicon will be missing",
        ))
        .app_context(Board::seeded())
        .app_context(RateLimiter::new())
        .app_context(pool)
        .build();

    topcoat::start(router)
        .await
        .expect("failed to bind; check HOST and PORT (HOST must be 0.0.0.0 behind a proxy)");
}
