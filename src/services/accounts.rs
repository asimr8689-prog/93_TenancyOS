use chrono::{Duration, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use super::audit;
use crate::auth::{jwt, password, AuthUser, Permission, Role};
use crate::config::Config;
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::{Session, User};
use crate::repositories::{leasing, system};
use crate::schema::{sessions, users};

const MAX_FAILED_LOGINS: i32 = 5;
const LOCK_MINUTES: i64 = 15;

pub fn create_user(
    c: &mut PgConnection,
    email: &str,
    password_plain: &str,
    full_name: &str,
    phone: Option<String>,
    role: Role,
) -> AppResult<User> {
    let now = Utc::now();
    let user = User {
        id: Uuid::new_v4(),
        email: email.trim().to_lowercase(),
        password_hash: password::hash(password_plain)?,
        full_name: full_name.trim().into(),
        phone,
        role: role.as_str().into(),
        status: "active".into(),
        failed_logins: 0,
        locked_until: None,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(users::table).values(&user).execute(c)?;
    Ok(user)
}

fn open_session(c: &mut PgConnection, config: &Config, user: User) -> AppResult<AuthResponse> {
    let now = Utc::now();
    let session = Session {
        id: Uuid::new_v4(),
        user_id: user.id,
        expires_at: now + Duration::minutes(config.jwt_ttl_minutes),
        revoked_at: None,
        created_at: now,
    };
    diesel::insert_into(sessions::table).values(&session).execute(c)?;
    let token = jwt::issue(&config.jwt_secret, user.id, session.id, config.jwt_ttl_minutes)?;
    Ok(AuthResponse { token, expires_at: session.expires_at, user })
}

/// Public sign-up only ever creates tenant accounts. A tenant record is linked
/// afterwards by property staff, never matched automatically by email.
pub fn register(c: &mut PgConnection, config: &Config, r: Register) -> AppResult<AuthResponse> {
    c.transaction(|c| {
        let user = create_user(c, &r.email, &r.password, &r.full_name, r.phone, Role::Tenant)?;
        audit(c, Some(user.id), "user.registered", "user", user.id, None, serde_json::json!({}))?;
        open_session(c, config, user)
    })
}

pub fn login(c: &mut PgConnection, config: &Config, r: Login) -> AppResult<AuthResponse> {
    let invalid = || AppError::Unauthorized("Invalid email or password".into());
    // Deliberately not one transaction: the failed-attempt counter must survive the error.
    let Some(user) = system::user_by_email(c, &r.email)? else {
        let _ = password::hash(&r.password); // keep timing similar for unknown emails
        return Err(invalid());
    };
    if user.locked_until.is_some_and(|t| t > Utc::now()) {
        return Err(AppError::Unauthorized("Account is temporarily locked after repeated failures".into()));
    }
    if !password::verify(&r.password, &user.password_hash) {
        let attempts: i32 = diesel::update(users::table.find(user.id))
            .set(users::failed_logins.eq(users::failed_logins + 1))
            .returning(users::failed_logins)
            .get_result(c)?;
        if attempts >= MAX_FAILED_LOGINS {
            diesel::update(users::table.find(user.id))
                .set((
                    users::failed_logins.eq(0),
                    users::locked_until.eq(Some(Utc::now() + Duration::minutes(LOCK_MINUTES))),
                ))
                .execute(c)?;
        }
        return Err(invalid());
    }
    if user.status != "active" {
        return Err(AppError::Unauthorized("Account is not active".into()));
    }
    diesel::update(users::table.find(user.id))
        .set((users::failed_logins.eq(0), users::locked_until.eq(None::<chrono::DateTime<Utc>>)))
        .execute(c)?;
    open_session(c, config, user)
}

pub fn logout(c: &mut PgConnection, who: &AuthUser) -> AppResult<()> {
    diesel::update(sessions::table.find(who.session_id)).set(sessions::revoked_at.eq(Some(Utc::now()))).execute(c)?;
    Ok(())
}

fn revoke_sessions(c: &mut PgConnection, user: Uuid, keep: Option<Uuid>) -> AppResult<()> {
    let open = sessions::user_id.eq(user).and(sessions::revoked_at.is_null());
    diesel::update(sessions::table.filter(open).filter(sessions::id.ne(keep.unwrap_or_else(Uuid::nil))))
        .set(sessions::revoked_at.eq(Some(Utc::now())))
        .execute(c)?;
    Ok(())
}

pub fn me(c: &mut PgConnection, who: &AuthUser) -> AppResult<Me> {
    Ok(Me {
        user: system::user(c, who.id)?,
        permissions: who.role.permissions().to_vec(),
        tenant_id: leasing::tenant_by_user(c, who.id)?.map(|t| t.id),
    })
}

pub fn update_profile(c: &mut PgConnection, who: &AuthUser, r: UpdateProfile) -> AppResult<User> {
    let mut user = system::user(c, who.id)?;
    user.full_name = r.full_name.trim().into();
    user.phone = r.phone;
    user.updated_at = Utc::now();
    diesel::update(users::table.find(user.id)).set(&user).execute(c)?;
    Ok(user)
}

pub fn change_password(c: &mut PgConnection, who: &AuthUser, r: ChangePassword) -> AppResult<()> {
    c.transaction(|c| {
        let user = system::user(c, who.id)?;
        if !password::verify(&r.current_password, &user.password_hash) {
            return Err(AppError::Unprocessable("Current password is incorrect".into()));
        }
        diesel::update(users::table.find(who.id))
            .set((users::password_hash.eq(password::hash(&r.new_password)?), users::updated_at.eq(Utc::now())))
            .execute(c)?;
        revoke_sessions(c, who.id, Some(who.session_id))?;
        audit(c, Some(who.id), "user.password_changed", "user", who.id, None, serde_json::json!({}))
    })
}

pub fn admin_create(c: &mut PgConnection, who: &AuthUser, r: CreateUser) -> AppResult<User> {
    who.require(Permission::ManageUsers)?;
    c.transaction(|c| {
        let user = create_user(c, &r.email, &r.password, &r.full_name, r.phone, r.role)?;
        audit(c, Some(who.id), "user.created", "user", user.id, None, serde_json::json!({"role": user.role}))?;
        Ok(user)
    })
}

pub fn admin_update(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: UpdateUser) -> AppResult<User> {
    who.require(Permission::ManageUsers)?;
    if id == who.id {
        return Err(AppError::Unprocessable("You cannot change your own role or status".into()));
    }
    c.transaction(|c| {
        let mut user = system::user(c, id)?;
        let before = serde_json::json!({"role": user.role, "status": user.status});
        if let Some(role) = r.role {
            user.role = role.as_str().into();
        }
        if let Some(status) = r.status {
            user.status = status.as_str().into();
            user.failed_logins = 0;
            user.locked_until = None;
        }
        user.updated_at = Utc::now();
        diesel::update(users::table.find(id)).set(&user).execute(c)?;
        revoke_sessions(c, id, None)?;
        let detail = serde_json::json!({"before": before, "after": {"role": user.role, "status": user.status}});
        audit(c, Some(who.id), "user.updated", "user", id, None, detail)?;
        Ok(user)
    })
}
