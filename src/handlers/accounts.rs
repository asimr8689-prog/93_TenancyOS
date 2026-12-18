use actix_web::{get, patch, post, put, web, HttpResponse};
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
use crate::repositories::system;
use crate::services::accounts;

/// Public sign-up; always creates a tenant-role account.
#[utoipa::path(
    tag = "Auth",
    request_body = Register,
    responses((status = 201, body = AuthResponse), (status = "4XX", body = ErrorResponse)),
    security(())
)]
#[post("/auth/register")]
pub async fn register(state: web::Data<AppState>, body: ValidJson<Register>) -> AppResult<HttpResponse> {
    let body = body.0;
    let cfg = state.config.clone();
    let result = db::run(&state.pool, move |c| accounts::register(c, &cfg, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

/// Returns a bearer token. Five failures lock the account for 15 minutes.
#[utoipa::path(
    tag = "Auth",
    request_body = Login,
    responses((status = 200, body = AuthResponse), (status = "4XX", body = ErrorResponse)),
    security(())
)]
#[post("/auth/login")]
pub async fn login(state: web::Data<AppState>, body: ValidJson<Login>) -> AppResult<HttpResponse> {
    let body = body.0;
    let cfg = state.config.clone();
    let result = db::run(&state.pool, move |c| accounts::login(c, &cfg, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Revokes the current session.
#[utoipa::path(
    tag = "Auth",
    responses((status = 200, body = Message), (status = "4XX", body = ErrorResponse))
)]
#[post("/auth/logout")]
pub async fn logout(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result =
        db::run(&state.pool, move |c| accounts::logout(c, &who).map(|_| Message { message: "Logged out".into() }))
            .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Auth",
    responses((status = 200, body = Me), (status = "4XX", body = ErrorResponse))
)]
#[get("/auth/me")]
pub async fn me(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let result = db::run(&state.pool, move |c| accounts::me(c, &who)).await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Auth",
    request_body = UpdateProfile,
    responses((status = 200, body = User), (status = "4XX", body = ErrorResponse))
)]
#[put("/auth/me")]
pub async fn update_profile(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<UpdateProfile>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| accounts::update_profile(c, &who, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Also revokes all other sessions.
#[utoipa::path(
    tag = "Auth",
    request_body = ChangePassword,
    responses((status = 200, body = Message), (status = "4XX", body = ErrorResponse))
)]
#[post("/auth/change-password")]
pub async fn change_password(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<ChangePassword>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| {
        accounts::change_password(c, &who, body).map(|_| Message { message: "Password changed".into() })
    })
    .await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Filters: q, status, role. Sort: email, full_name, created_at.
#[utoipa::path(
    tag = "Users",
    params(ListParams),
    responses((status = 200, body = Page<User>), (status = "4XX", body = ErrorResponse))
)]
#[get("/users")]
pub async fn list_users(
    state: web::Data<AppState>,
    who: AuthUser,
    query: web::Query<ListParams>,
) -> AppResult<HttpResponse> {
    let q = query.into_inner();
    let result =
        db::run(&state.pool, move |c| who.require(Permission::ManageUsers).and_then(|_| system::list_users(c, &q)))
            .await?;
    Ok(HttpResponse::Ok().json(result))
}

#[utoipa::path(
    tag = "Users",
    request_body = CreateUser,
    responses((status = 201, body = User), (status = "4XX", body = ErrorResponse))
)]
#[post("/users")]
pub async fn create_user(
    state: web::Data<AppState>,
    who: AuthUser,
    body: ValidJson<CreateUser>,
) -> AppResult<HttpResponse> {
    let body = body.0;
    let result = db::run(&state.pool, move |c| accounts::admin_create(c, &who, body)).await?;
    Ok(HttpResponse::Created().json(result))
}

#[utoipa::path(
    tag = "Users",
    responses((status = 200, body = User), (status = "4XX", body = ErrorResponse))
)]
#[get("/users/{id}")]
pub async fn get_user(state: web::Data<AppState>, who: AuthUser, path: web::Path<Uuid>) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let result =
        db::run(&state.pool, move |c| who.require(Permission::ManageUsers).and_then(|_| system::user(c, id))).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// Change role or account status; revokes the user's sessions.
#[utoipa::path(
    tag = "Users",
    request_body = UpdateUser,
    responses((status = 200, body = User), (status = "4XX", body = ErrorResponse))
)]
#[patch("/users/{id}")]
pub async fn update_user(
    state: web::Data<AppState>,
    who: AuthUser,
    path: web::Path<Uuid>,
    body: ValidJson<UpdateUser>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    let body = body.0;
    let result = db::run(&state.pool, move |c| accounts::admin_update(c, &who, id, body)).await?;
    Ok(HttpResponse::Ok().json(result))
}

/// The fixed role/permission matrix.
#[utoipa::path(
    tag = "Users",
    responses((status = 200, body = Vec<RoleInfo>), (status = "4XX", body = ErrorResponse))
)]
#[get("/roles")]
pub async fn list_roles(state: web::Data<AppState>, who: AuthUser) -> AppResult<HttpResponse> {
    let _ = (&state, &who);
    Ok(HttpResponse::Ok().json(
        Role::ALL.iter().map(|r| RoleInfo { role: *r, permissions: r.permissions().to_vec() }).collect::<Vec<_>>(),
    ))
}
