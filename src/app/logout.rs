use topcoat::{
    Result,
    context::Cx,
    router::{
        error::{SeeOther, see_other},
        route,
    },
};

use crate::auth::log_out;

// POST only: a GET would let any page log a user out with an image tag
#[route(POST)]
async fn logout(cx: &Cx) -> Result<SeeOther> {
    log_out(cx).await?;
    Ok(see_other("/"))
}
