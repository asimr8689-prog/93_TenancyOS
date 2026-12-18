use actix_web::{get, post, put, web, HttpResponse};
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, Permission};
use crate::db;
use crate::dto::common::{ListParams, Page};
use crate::dto::requests::*;
use crate::dto::responses::*;
use crate::errors::{AppResult, ErrorResponse};
use crate::middleware::ValidJson;
use crate::models::*;
use crate::repositories::operations;
use crate::services::{inspections, maintenance, vendors};

/// Filters: property_id, unit_id, status, priority, category, q. Sort: created_at, priority, status.
#[utoipa::path(
    tag = "Maintenance",
    params(ListParams),
    responses((status = 200, body = Page<MaintenanceRequest>), (status = "4XX", body = ErrorResponse))
)]
#[get("/maintenance")]
pub async fn list_requests(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result =
        db::run(&state.pool, move |c| maintenance::viewer(c, &who).and_then(|v| operations::list_requests(c, &v, &q)))
            .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Maintenance",
    request_body = CreateMaintenance,
    responses((status = 201, body = MaintenanceRequest), (status = "4XX", body = ErrorResponse))
)]
#[post("/maintenance")]
pub async fn create_request(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateMaintenance>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Request with progress history; work orders are hidden from tenants.
#[utoipa::path(
    tag = "Maintenance",
    responses((status = 200, body = WorkOrderList), (status = "4XX", body = ErrorResponse))
)]
#[get("/maintenance/{id}")]
pub async fn get_request(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| maintenance::get(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Maintenance",
    request_body = Triage,
    responses((status = 200, body = MaintenanceRequest), (status = "4XX", body = ErrorResponse))
)]
#[post("/maintenance/{id}/triage")]
pub async fn triage_request(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<Triage>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::triage(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Maintenance",
    request_body = CloseRequest,
    responses((status = 200, body = MaintenanceRequest), (status = "4XX", body = ErrorResponse))
)]
#[post("/maintenance/{id}/close")]
pub async fn close_request(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CloseRequest>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::close(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Maintenance",
    request_body = ConfirmCompletion,
    responses((status = 200, body = MaintenanceRequest), (status = "4XX", body = ErrorResponse))
)]
#[post("/maintenance/{id}/confirm")]
pub async fn confirm_request(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<ConfirmCompletion>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::confirm(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Maintenance",
    request_body = CreateWorkOrder,
    responses((status = 201, body = WorkOrder), (status = "4XX", body = ErrorResponse))
)]
#[post("/maintenance/{id}/work-orders")]
pub async fn create_work_order(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateWorkOrder>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::create_work_order(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Active technicians for assignment.
#[utoipa::path(
    tag = "Maintenance",
    responses((status = 200, body = Vec<Technician>), (status = "4XX", body = ErrorResponse))
)]
#[get("/technicians")]
pub async fn list_technicians(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| maintenance::technicians(c, &who)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Technicians see only their own. Filters: property_id, status.
#[utoipa::path(
    tag = "Maintenance",
    params(ListParams),
    responses((status = 200, body = Page<WorkOrder>), (status = "4XX", body = ErrorResponse))
)]
#[get("/work-orders")]
pub async fn list_work_orders(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        maintenance::viewer(c, &who).and_then(|v| operations::list_work_orders(c, &v, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

/// start, hold, resume, complete, cancel.
#[utoipa::path(
    tag = "Maintenance",
    request_body = WorkOrderStatus,
    responses((status = 200, body = WorkOrder), (status = "4XX", body = ErrorResponse))
)]
#[post("/work-orders/{id}/status")]
pub async fn update_work_order(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<WorkOrderStatus>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| maintenance::progress(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: property_id, unit_id, status, from/to.
#[utoipa::path(
    tag = "Inspections",
    params(ListParams),
    responses((status = 200, body = Page<Inspection>), (status = "4XX", body = ErrorResponse))
)]
#[get("/inspections")]
pub async fn list_inspections(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        inspections::view_filter(c, &who).and_then(|(s, l)| operations::list_inspections(c, &s, l, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Pre-fills the default checklist.
#[utoipa::path(
    tag = "Inspections",
    request_body = CreateInspection,
    responses((status = 201, body = InspectionDetail), (status = "4XX", body = ErrorResponse))
)]
#[post("/inspections")]
pub async fn create_inspection(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateInspection>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    responses((status = 200, body = InspectionDetail), (status = "4XX", body = ErrorResponse))
)]
#[get("/inspections/{id}")]
pub async fn get_inspection(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| inspections::get(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    request_body = RecordItems,
    responses((status = 200, body = InspectionDetail), (status = "4XX", body = ErrorResponse))
)]
#[put("/inspections/{id}/items")]
pub async fn record_inspection_items(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<RecordItems>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::record_items(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    request_body = CompleteInspection,
    responses((status = 200, body = Inspection), (status = "4XX", body = ErrorResponse))
)]
#[post("/inspections/{id}/complete")]
pub async fn complete_inspection(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CompleteInspection>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::complete(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    responses((status = 200, body = Inspection), (status = "4XX", body = ErrorResponse))
)]
#[post("/inspections/{id}/cancel")]
pub async fn cancel_inspection(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| inspections::cancel(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    request_body = CreateDamage,
    responses((status = 201, body = DamageReport), (status = "4XX", body = ErrorResponse))
)]
#[post("/inspections/{id}/damages")]
pub async fn create_damage(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateDamage>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::report_damage(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Inspections",
    request_body = ResolveDamage,
    responses((status = 200, body = DamageReport), (status = "4XX", body = ErrorResponse))
)]
#[post("/damages/{id}/resolve")]
pub async fn resolve_damage(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<ResolveDamage>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::resolve_damage(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Deducts from the lease deposit.
#[utoipa::path(
    tag = "Inspections",
    request_body = ChargeDamage,
    responses((status = 200, body = DamageReport), (status = "4XX", body = ErrorResponse))
)]
#[post("/damages/{id}/charge")]
pub async fn charge_damage(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<ChargeDamage>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| inspections::charge_damage(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: q, status, category.
#[utoipa::path(
    tag = "Vendors",
    params(ListParams),
    responses((status = 200, body = Page<Vendor>), (status = "4XX", body = ErrorResponse))
)]
#[get("/vendors")]
pub async fn list_vendors(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        who.require(Permission::ViewVendors).and_then(|_| operations::list_vendors(c, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Vendors",
    request_body = VendorInput,
    responses((status = 201, body = VendorDetail), (status = "4XX", body = ErrorResponse))
)]
#[post("/vendors")]
pub async fn create_vendor(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<VendorInput>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| vendors::save(c, &who, None, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Vendors",
    responses((status = 200, body = VendorDetail), (status = "4XX", body = ErrorResponse))
)]
#[get("/vendors/{id}")]
pub async fn get_vendor(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| vendors::get(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Vendors",
    request_body = VendorInput,
    responses((status = 200, body = VendorDetail), (status = "4XX", body = ErrorResponse))
)]
#[put("/vendors/{id}")]
pub async fn update_vendor(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<VendorInput>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| vendors::save(c, &who, Some(id), body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Vendors",
    responses((status = 200, body = VendorHistory), (status = "4XX", body = ErrorResponse))
)]
#[get("/vendors/{id}/history")]
pub async fn vendor_history(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| vendors::history(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}
