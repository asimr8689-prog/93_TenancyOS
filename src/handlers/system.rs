use actix_web::{get, post, web, HttpResponse};
use diesel::prelude::*;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, Permission};
use crate::db;
use crate::dto::common::{ListParams, Page};
use crate::dto::responses::*;
use crate::errors::{AppError, AppResult, ErrorResponse};
use crate::models::*;
use crate::repositories::system;
use crate::services::{self as services, leases, notifications, reports};

/// The caller's own history. Filter: status=unread|read.
#[utoipa::path(
    tag = "Notifications",
    params(ListParams),
    responses((status = 200, body = Page<Notification>), (status = "4XX", body = ErrorResponse))
)]
#[get("/notifications")]
pub async fn list_notifications(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| system::list_notifications(c, who.id, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Notifications",
    responses((status = 200, body = Message), (status = "4XX", body = ErrorResponse))
)]
#[post("/notifications/{id}/read")]
pub async fn read_notification(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| mark_read(c, &who, Some(id))).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Notifications",
    responses((status = 200, body = Message), (status = "4XX", body = ErrorResponse))
)]
#[post("/notifications/read-all")]
pub async fn read_all_notifications(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| mark_read(c, &who, None)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Expires leases and creates due reminders. Idempotent.
#[utoipa::path(
    tag = "Notifications",
    responses((status = 200, body = JobResult), (status = "4XX", body = ErrorResponse))
)]
#[post("/jobs/run")]
pub async fn run_jobs(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| who.require(Permission::RunJobs).and_then(|_| run_all_jobs(c))).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, to (as-of date).
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = OccupancyReport), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/occupancy")]
pub async fn occupancy_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::occupancy(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, from, to.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<FinancialSummary>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/financial")]
pub async fn financial_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::financial(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Monthly collections. Filters: property_id, from, to.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<IncomeRow>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/rental-income")]
pub async fn rental_income_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::rental_income(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filter: property_id.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<OutstandingRow>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/outstanding")]
pub async fn outstanding_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::outstanding(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, to (default 90 days).
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<ExpiringLease>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/lease-expirations")]
pub async fn lease_expiry_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::expiring(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, from, to.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<MaintenanceCostRow>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/maintenance-costs")]
pub async fn maintenance_cost_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::maintenance_costs(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, from, to.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = Vec<PerformanceRow>), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/property-performance")]
pub async fn performance_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::performance(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filter: property_id.
#[utoipa::path(
    tag = "Reports",
    params(ListParams),
    responses((status = 200, body = TenancyStats), (status = "4XX", body = ErrorResponse))
)]
#[get("/reports/tenancy")]
pub async fn tenancy_report(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| reports::tenancy(c, &who, &q)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Admin sees all; auditors their properties. Filters: property_id, entity_type, from, to.
#[utoipa::path(
    tag = "Audit",
    params(ListParams),
    responses((status = 200, body = Page<AuditLog>), (status = "4XX", body = ErrorResponse))
)]
#[get("/audit-logs")]
pub async fn list_audit(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        who.require(Permission::ViewAudit)
            .and_then(|_| services::scope(c, &who))
            .and_then(|s| system::list_audit(c, &s, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

fn mark_read(c: &mut PgConnection, who: &AuthUser, id: Option<Uuid>) -> AppResult<Message> {
    use crate::schema::notifications;
    let mut target = diesel::update(notifications::table)
        .set(notifications::read_at.eq(Some(chrono::Utc::now())))
        .filter(notifications::user_id.eq(who.id))
        .into_boxed();
    if let Some(id) = id {
        target = target.filter(notifications::id.eq(id));
    }
    let changed = target.execute(c)?;
    if id.is_some() && changed == 0 {
        return Err(AppError::NotFound("Notification"));
    }
    Ok(Message { message: format!("{changed} marked as read") })
}

/// Shared by the endpoint and the background task.
pub fn run_all_jobs(c: &mut PgConnection) -> AppResult<JobResult> {
    Ok(JobResult { leases_expired: leases::expire_due(c)?, notifications_created: notifications::run_reminders(c)? })
}
