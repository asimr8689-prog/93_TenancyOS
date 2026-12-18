use actix_web::{delete, get, post, put, web, HttpResponse};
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
use crate::repositories::portfolio;
use crate::services::{self as services, properties};

/// Filters: q, status. Sort: name, code, city, created_at.
#[utoipa::path(
    tag = "Properties",
    params(ListParams),
    responses((status = 200, body = Page<Property>), (status = "4XX", body = ErrorResponse))
)]
#[get("/properties")]
pub async fn list_properties(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        who.require(Permission::ViewProperties)
            .and_then(|_| services::scope(c, &who))
            .and_then(|s| portfolio::list_properties(c, &s, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Administrator only.
#[utoipa::path(
    tag = "Properties",
    request_body = PropertyInput,
    responses((status = 201, body = Property), (status = "4XX", body = ErrorResponse))
)]
#[post("/properties")]
pub async fn create_property(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<PropertyInput>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Properties",
    responses((status = 200, body = PropertyDetail), (status = "4XX", body = ErrorResponse))
)]
#[get("/properties/{id}")]
pub async fn get_property(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| properties::get(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Properties",
    request_body = UpdateProperty,
    responses((status = 200, body = Property), (status = "4XX", body = ErrorResponse))
)]
#[put("/properties/{id}")]
pub async fn update_property(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<UpdateProperty>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::update(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Ownership and management records.
#[utoipa::path(
    tag = "Properties",
    responses((status = 200, body = Vec<Assignment>), (status = "4XX", body = ErrorResponse))
)]
#[get("/properties/{id}/assignments")]
pub async fn list_assignments(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| properties::assignments(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Administrator only; grants property access.
#[utoipa::path(
    tag = "Properties",
    request_body = CreateAssignment,
    responses((status = 201, body = Assignment), (status = "4XX", body = ErrorResponse))
)]
#[post("/properties/{id}/assignments")]
pub async fn create_assignment(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateAssignment>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::assign(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Ends the assignment and its access immediately.
#[utoipa::path(
    tag = "Properties",
    responses((status = 200, body = Assignment), (status = "4XX", body = ErrorResponse))
)]
#[delete("/properties/{id}/assignments/{child}")]
pub async fn end_assignment(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<(Uuid, Uuid)>,
) -> AppResult<HttpResponse> {
    let (id, child) = path.into_inner();
    let result = db::run(&state.pool, move |c| properties::end_assignment(c, &who, id, child)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Properties",
    request_body = CreateBuilding,
    responses((status = 201, body = Building), (status = "4XX", body = ErrorResponse))
)]
#[post("/properties/{id}/buildings")]
pub async fn create_building(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateBuilding>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::add_building(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Properties",
    request_body = SetAmenities,
    responses((status = 200, body = Vec<Amenity>), (status = "4XX", body = ErrorResponse))
)]
#[put("/properties/{id}/amenities")]
pub async fn set_property_amenities(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<SetAmenities>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::set_property_amenities(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Properties",
    request_body = UnitInput,
    responses((status = 201, body = Unit), (status = "4XX", body = ErrorResponse))
)]
#[post("/properties/{id}/units")]
pub async fn create_unit(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<UnitInput>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::add_unit(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Filters: property_id, status, q. Sort: unit_number, market_rent, created_at.
#[utoipa::path(
    tag = "Units",
    params(ListParams),
    responses((status = 200, body = Page<Unit>), (status = "4XX", body = ErrorResponse))
)]
#[get("/units")]
pub async fn list_units(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result = db::run(&state.pool, move |c| {
        who.require(Permission::ViewProperties)
            .and_then(|_| services::scope(c, &who))
            .and_then(|s| portfolio::list_units(c, &s, &q))
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Units",
    responses((status = 200, body = UnitDetail), (status = "4XX", body = ErrorResponse))
)]
#[get("/units/{id}")]
pub async fn get_unit(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result = db::run(&state.pool, move |c| properties::get_unit(c, &who, id)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Units",
    request_body = UpdateUnit,
    responses((status = 200, body = Unit), (status = "4XX", body = ErrorResponse))
)]
#[put("/units/{id}")]
pub async fn update_unit(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<UpdateUnit>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::update_unit(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Units",
    request_body = CreateRoom,
    responses((status = 201, body = Room), (status = "4XX", body = ErrorResponse))
)]
#[post("/units/{id}/rooms")]
pub async fn create_room(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<CreateRoom>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::add_room(c, &who, id, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Units",
    request_body = SetAmenities,
    responses((status = 200, body = Vec<Amenity>), (status = "4XX", body = ErrorResponse))
)]
#[put("/units/{id}/amenities")]
pub async fn set_unit_amenities(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<SetAmenities>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::set_unit_amenities(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Units",
    responses((status = 200, body = Vec<Amenity>), (status = "4XX", body = ErrorResponse))
)]
#[get("/amenities")]
pub async fn list_amenities(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| properties::list_amenities(c, &who)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Units",
    request_body = CreateAmenity,
    responses((status = 201, body = Amenity), (status = "4XX", body = ErrorResponse))
)]
#[post("/amenities")]
pub async fn create_amenity(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateAmenity>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| properties::create_amenity(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}
