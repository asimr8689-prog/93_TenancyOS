use actix_web::{get, post, web, HttpResponse};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::db;
use crate::dto::common::{ListParams, Page};
use crate::dto::requests::*;
use crate::dto::responses::*;
use crate::errors::{AppError, AppResult, ErrorResponse};
use crate::middleware::{IdempotencyKey, ValidJson};
use crate::models::*;
use crate::repositories::finance as finance_repo;
use crate::services::finance;

/// Rent schedule and charges. Filters: property_id, lease_id, tenant_id, status (or overdue), from/to (due date), q. Sort: due_date, amount, created_at.
#[utoipa::path(
    tag = "Finance",
    params(ListParams),
    responses((status = 200, body = Page<Invoice>), (status = "4XX", body = ErrorResponse))
)]
#[get("/invoices")]
pub async fn list_invoices(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        finance::view_filter(c, &who).and_then(|(s, t)| finance_repo::list_invoices(c, &s, t, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    request_body = CreateCharge,
    responses((status = 201, body = Invoice), (status = "4XX", body = ErrorResponse))
)]
#[post("/invoices")]
pub async fn create_charge(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateCharge>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| finance::create_charge(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Finance",
    responses((status = 200, body = Invoice), (status = "4XX", body = ErrorResponse))
)]
#[get("/invoices/{id}")]
pub async fn get_invoice(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| finance::get_invoice(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    request_body = Reason,
    responses((status = 200, body = Invoice), (status = "4XX", body = ErrorResponse))
)]
#[post("/invoices/{id}/void")]
pub async fn void_invoice(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<Reason>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| finance::void_invoice(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    responses((status = 200, body = LateFeeResult), (status = "4XX", body = ErrorResponse))
)]
#[post("/billing/late-fees")]
pub async fn apply_late_fees(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| finance::apply_late_fees(c, &who)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, lease_id, tenant_id, status, from/to, q. Sort: paid_on, amount, created_at.
#[utoipa::path(
    tag = "Finance",
    params(ListParams),
    responses((status = 200, body = Page<Payment>), (status = "4XX", body = ErrorResponse))
)]
#[get("/payments")]
pub async fn list_payments(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        finance::view_filter(c, &who).and_then(|(s, t)| finance_repo::list_payments(c, &s, t, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

/// 201 when recorded, 200 when the same Idempotency-Key is replayed.
#[utoipa::path(
    tag = "Finance",
    request_body = RecordPayment,
    params(("Idempotency-Key" = String, Header, description = "8-100 characters, unique per payment")),
    responses((status = 201, body = Payment), (status = "4XX", body = ErrorResponse))
)]
#[post("/payments")]
pub async fn record_payment(
    state: web::Data<AppState>,
    who: AuthUser,
    key: IdempotencyKey,
    body: ValidJson<RecordPayment>,
) -> AppResult<HttpResponse> {
    let key = key.0;
    let body = body.0;
    let (payment, replayed) = db::run(&state.pool, move |c| finance::record_payment(c, &who, &key, body)).await?;
    let mut response = if replayed { HttpResponse::Ok() } else { HttpResponse::Created() };
    Ok(response.json(payment))
}

/// Tenant self-service stand-in for a gateway. No money moves.
#[utoipa::path(
    tag = "Finance",
    request_body = SimulatePayment,
    params(("Idempotency-Key" = String, Header, description = "8-100 characters, unique per payment")),
    responses((status = 201, body = Payment), (status = "4XX", body = ErrorResponse))
)]
#[post("/payments/simulate")]
pub async fn simulate_payment(
    state: web::Data<AppState>,
    who: AuthUser,
    key: IdempotencyKey,
    body: ValidJson<SimulatePayment>,
) -> AppResult<HttpResponse> {
    let key = key.0;
    let body = body.0;
    let (payment, replayed) = db::run(&state.pool, move |c| finance::simulate_payment(c, &who, &key, body)).await?;
    let mut response = if replayed { HttpResponse::Ok() } else { HttpResponse::Created() };
    Ok(response.json(payment))
}

#[utoipa::path(
    tag = "Finance",
    request_body = Reason,
    responses((status = 200, body = Payment), (status = "4XX", body = ErrorResponse))
)]
#[post("/payments/{id}/reverse")]
pub async fn reverse_payment(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<Reason>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| finance::reverse_payment(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    responses((status = 200, body = Vec<Balance>), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases/{id}/balance")]
pub async fn lease_balance(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| finance::lease_balance(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    responses((status = 200, body = DepositLedger), (status = "4XX", body = ErrorResponse))
)]
#[get("/leases/{id}/deposit")]
pub async fn deposit_ledger(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| finance::deposit_ledger(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Finance",
    request_body = CreateDepositTransaction,
    responses((status = 201, body = DepositTransaction), (status = "4XX", body = ErrorResponse))
)]
#[post("/leases/{id}/deposit")]
pub async fn create_deposit_transaction(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateDepositTransaction>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| finance::add_deposit(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Deposit refunds. Filters: property_id, lease_id.
#[utoipa::path(
    tag = "Finance",
    params(ListParams),
    responses((status = 200, body = Page<DepositTransaction>), (status = "4XX", body = ErrorResponse))
)]
#[get("/refunds")]
pub async fn list_refunds(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        finance::view_filter(c, &who).and_then(|(s, t)| {
            if t.is_some() {
                Err(AppError::Forbidden)
            } else {
                finance_repo::list_refunds(c, &s, &q)
            }
        })
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}
