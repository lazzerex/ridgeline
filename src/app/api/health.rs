use sqlx::postgres::PgPool;
use topcoat::{
    Result,
    context::{Cx, context},
    router::{error::service_unavailable, route},
};

use crate::repo;

#[route(GET)]
async fn health(cx: &Cx) -> Result<&'static str> {
    let pool: &PgPool = context(cx);
    match repo::ping(pool).await {
        Ok(()) => Ok("ok"),
        Err(error) => {
            eprintln!("health check failed: {error}");
            Err(service_unavailable(5).into())
        }
    }
}
