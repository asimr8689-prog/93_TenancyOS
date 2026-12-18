use std::{future::Future, pin::Pin};

use actix_web::{dev::Payload, web, FromRequest, HttpRequest};
use chrono::Utc;
use diesel::prelude::*;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{jwt, Permission, Role};
use crate::errors::{AppError, AppResult};
use crate::schema::{sessions, users};

/// The authenticated caller. Role and account status are read from the database on
/// every request so suspensions, role changes and logouts take effect immediately.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub role: Role,
    pub session_id: Uuid,
}

impl AuthUser {
    pub fn require(&self, p: Permission) -> AppResult<()> {
        if self.role.can(p) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl FromRequest for AuthUser {
    type Error = AppError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>>>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let state = req.app_data::<web::Data<AppState>>().cloned();
        let token = req
            .headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(str::to_owned);
        Box::pin(async move {
            let state = state.ok_or_else(|| AppError::Internal("missing app state".into()))?;
            let token = token.ok_or_else(|| AppError::Unauthorized("Authentication required".into()))?;
            let claims = jwt::verify(&state.config.jwt_secret, &token)?;
            crate::db::run(&state.pool, move |c| {
                let row: Option<(String, String)> = sessions::table
                    .inner_join(users::table)
                    .filter(sessions::id.eq(claims.sid))
                    .filter(sessions::user_id.eq(claims.sub))
                    .filter(sessions::revoked_at.is_null())
                    .filter(sessions::expires_at.gt(Utc::now()))
                    .select((users::role, users::status))
                    .first(c)
                    .optional()?;
                match row {
                    Some((role, status)) if status == "active" => Ok(AuthUser {
                        id: claims.sub,
                        session_id: claims.sid,
                        role: Role::parse(&role).ok_or(AppError::Forbidden)?,
                    }),
                    _ => Err(AppError::Unauthorized("Session is no longer valid".into())),
                }
            })
            .await
        })
    }
}
