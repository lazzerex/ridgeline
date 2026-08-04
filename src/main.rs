mod app;
mod board;
mod components;
mod rate_limit;

use topcoat::{
    asset::{AssetBundle, RouterBuilderAssetExt},
    cookie::RouterBuilderCookieExt,
    router::RouterBuilderDiscoverExt,
};

use board::Board;
use rate_limit::RateLimiter;

#[tokio::main]
async fn main() {
    let router = app::router()
        .discover()
        .cookies()
        .assets(AssetBundle::load().expect(
            "asset bundle not found; run `topcoat asset bundle` after building, or the \
             stylesheet and favicon will be missing",
        ))
        .app_context(Board::seeded())
        .app_context(RateLimiter::new())
        .build();

    topcoat::start(router)
        .await
        .expect("failed to bind; check HOST and PORT (HOST must be 0.0.0.0 behind a proxy)");
}
