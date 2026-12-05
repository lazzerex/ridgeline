mod app;
mod auth;
mod components;
mod config;
mod content;
mod db;
mod ingest;
mod rate_limit;
mod repo;

use topcoat::{
    asset::{AssetBundle, RouterBuilderAssetExt},
    cookie::CookieLayer,
    router::RouterBuilderDiscoverExt,
    runtime::RuntimeLayer,
};

use config::BaseUrl;
use rate_limit::RateLimiter;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();

    let pool = db::connect()
        .await
        .expect("could not reach the database; check DATABASE_URL");
    sqlx::migrate!()
        .run(&pool)
        .await
        .expect("database migrations failed");

    tokio::spawn(ingest::worker(pool.clone()));

    let router = app::router()
        .discover()
        .with(RateLimiter::new())
        .with(BaseUrl::from_env())
        .with(pool)
        .assets(AssetBundle::load().expect(
            "asset bundle not found; run `topcoat asset bundle` after building, or the \
             stylesheet and favicon will be missing",
        ))
        .layer(CookieLayer::new())
        .layer(RuntimeLayer::new())
        .build();

    topcoat::start(router)
        .await
        .expect("failed to bind; check HOST and PORT (HOST must be 0.0.0.0 behind a proxy)");
}
