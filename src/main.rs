mod app;
mod board;
mod components;

use topcoat::{
    asset::{AssetBundle, RouterBuilderAssetExt},
    cookie::RouterBuilderCookieExt,
    router::RouterBuilderDiscoverExt,
};

use board::Board;

#[tokio::main]
async fn main() {
    let router = app::router()
        .discover()
        .cookies()
        .assets(AssetBundle::load().unwrap())
        .app_context(Board::seeded())
        .build();

    topcoat::start(router).await.unwrap();
}
