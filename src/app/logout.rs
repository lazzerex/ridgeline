use topcoat::{
    Result,
    context::Cx,
    router::{
        error::{SeeOther, see_other},
        route,
    },
};

use crate::auth::log_out;

#[route(POST)]
async fn logout(cx: &Cx) -> Result<SeeOther> {
    log_out(cx).await?;
    Ok(see_other("/"))
}
