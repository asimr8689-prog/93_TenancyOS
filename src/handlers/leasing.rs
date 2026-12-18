use actix_web::{get, post, put, web, HttpResponse};
use diesel::prelude::*;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, Permission, Role};
use crate::db;
use crate::dto::common::{ListParams, Page};
use crate::dto::requests::*;
use crate::dto::responses::*;
use crate::errors::{AppResult, ErrorResponse};
use crate::middleware::ValidJson;
use crate::models::*;
use crate::repositories::{leasing, Scope};
use crate::services::{self as services, finance, leases, tenants};

/// Filters: q, status (verification), property_id. Sort: full_name, created_at.
#[utoipa::path(
    tag = "Tenants",
    params(ListParams),
    responses((status = 200, body = Page<Tenant>), (status = "4XX", body = ErrorResponse))
)]
#[get("/tenants")]
pub async fn list_tenants(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        who.require(Permission::ViewTenants)
            .and_then(|_| services::scope(c, &who))
            .and_then(|s| leasing::list_tenants(c, &s, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Tenants",
    request_body = CreateTenant,
    responses((status = 201, body = Tenant), (status = "4XX", body = ErrorResponse))
)]
#[post("/tenants")]
pub async fn create_tenant(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateTenant>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| tenants::create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Tenants",
    responses((status = 200, body = TenantDetail), (status = "4XX", body = ErrorResponse))
)]
#[get("/tenants/{id}")]
pub async fn get_tenant(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| tenants::get(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Staff, or the tenant editing their own contact details.
#[utoipa::path(
    tag = "Tenants",
    request_body = UpdateTenant,
    responses((status = 200, body = Tenant), (status = "4XX", body = ErrorResponse))
)]
#[put("/tenants/{id}")]
pub async fn update_tenant(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<UpdateTenant>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| tenants::update(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Tenants",
    request_body = VerifyTenant,
    responses((status = 200, body = Tenant), (status = "4XX", body = ErrorResponse))
)]
#[post("/tenants/{id}/verification")]
pub async fn verify_tenant(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<VerifyTenant>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| tenants::verify(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Links a registered tenant-role user to this record.
#[utoipa::path(
    tag = "Tenants",
    request_body = LinkAccount,
    responses((status = 200, body = Tenant), (status = "4XX", body = ErrorResponse))
)]
#[post("/tenants/{id}/account")]
pub async fn link_tenant_account(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<LinkAccount>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| tenants::link_account(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Tenants",
    responses((status = 200, body = Vec<TenantEvent>), (status = "4XX", body = ErrorResponse))
)]
#[get("/tenants/{id}/history")]
pub async fn tenant_history(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| tenants::history(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Tenants",
    responses((status = 200, body = Vec<Balance>), (status = "4XX", body = ErrorResponse))
)]
#[get("/tenants/{id}/balance")]
pub async fn tenant_balance(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| finance::tenant_balance(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, unit_id, tenant_id, status, from/to (end date), q. Sort: start_date, end_date, rent_amount, created_at.
#[utoipa::path(
    tag = "Leases",
    params(ListParams),
    responses((status = 200, body = Page<Lease>), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases")]
pub async fn list_leases(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| list_leases_for(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Creates a draft.
#[utoipa::path(
    tag = "Leases",
    request_body = LeaseInput,
    responses((status = 201, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases")]
pub async fn create_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<LeaseInput>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Leases",
    responses((status = 200, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases/{id}")]
pub async fn get_lease(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| leases::visible(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Drafts only.
#[utoipa::path(
    tag = "Leases",
    request_body = LeaseInput,
    responses((status = 200, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[put("/leases/{id}")]
pub async fn update_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<LeaseInput>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::update_draft(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Issues the rent schedule.
#[utoipa::path(
    tag = "Leases",
    request_body = VersionOnly,
    responses((status = 200, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/activate")]
pub async fn activate_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<VersionOnly>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::activate(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Creates and activates the follow-on lease.
#[utoipa::path(
    tag = "Leases",
    request_body = RenewLease,
    responses((status = 201, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/renew")]
pub async fn renew_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<RenewLease>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::renew(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Leases",
    request_body = TerminateLease,
    responses((status = 200, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/terminate")]
pub async fn terminate_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<TerminateLease>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::terminate(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Leases",
    request_body = VersionOnly,
    responses((status = 200, body = Lease), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/cancel")]
pub async fn cancel_lease(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<VersionOnly>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::cancel(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Leases",
    responses((status = 200, body = Vec<LeaseEvent>), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases/{id}/history")]
pub async fn lease_history(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| leases::history(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Leases",
    responses((status = 200, body = Vec<LeaseDocument>), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases/{id}/documents")]
pub async fn list_documents(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| leases::documents(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Metadata only; no file upload.
#[utoipa::path(
    tag = "Leases",
    request_body = CreateDocument,
    responses((status = 201, body = LeaseDocument), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/documents")]
pub async fn create_document(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateDocument>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| leases::add_document(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

fn list_leases_for(c: &mut PgConnection, who: &AuthUser, q: &ListParams) -> AppResult<Page<Lease>> {
    who.require(Permission::ViewLeases)?;
    if who.role == Role::Tenant {
        let own = leasing::tenant_by_user(c, who.id)?.map(|t| t.id).unwrap_or_else(Uuid::nil);
        return leasing::list_leases(c, &Scope::All, Some(own), q);
    }
    let scope = services::scope(c, who)?;
    leasing::list_leases(c, &scope, None, q)
}
