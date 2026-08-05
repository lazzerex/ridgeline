use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{error::service_unavailable, route},
};

use crate::repo;

// shallow on purpose: public, unauthenticated, and polled on a schedule
#[route(GET)]
async fn health(cx: &Cx) -> Result<&'static str> {
    let pool: &PgPool = app_context(cx);
    match repo::ping(pool).await {
        Ok(()) => Ok("ok"),
        Err(error) => {
            eprintln!("health check failed: {error}");
            Err(service_unavailable(5).into())
        }
    }
}
