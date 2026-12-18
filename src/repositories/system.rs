use diesel::prelude::*;
use uuid::Uuid;

use super::{order_by, paginate, Scope};
use crate::dto::common::{ListParams, Order, Page};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

pub fn user(c: &mut PgConnection, id: Uuid) -> AppResult<User> {
    users::table.find(id).select(User::as_select()).first(c).optional()?.ok_or(AppError::NotFound("User"))
}

pub fn user_by_email(c: &mut PgConnection, email: &str) -> AppResult<Option<User>> {
    Ok(users::table
        .filter(users::email.eq(email.trim().to_lowercase()))
        .select(User::as_select())
        .first(c)
        .optional()?)
}

pub fn list_users(c: &mut PgConnection, p: &ListParams) -> AppResult<Page<User>> {
    let key = p.sort_key("email");
    if !["email", "full_name", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = users::table.into_boxed::<diesel::pg::Pg>();
        if let Some(v) = &p.status {
            q = q.filter(users::status.eq(v.clone()));
        }
        if let Some(v) = &p.role {
            q = q.filter(users::role.eq(v.clone()));
        }
        if let Some(l) = p.like() {
            q = q.filter(users::email.ilike(l.clone()).or(users::full_name.ilike(l)));
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: users::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(User::as_select());
        match key {
            "full_name" => order_by!(q, users::full_name, d, users::id),
            "created_at" => order_by!(q, users::created_at, d, users::id),
            _ => order_by!(q, users::email, d, users::id),
        }
    })
}

pub fn list_notifications(c: &mut PgConnection, user: Uuid, p: &ListParams) -> AppResult<Page<Notification>> {
    let build = || {
        let mut q = notifications::table.into_boxed::<diesel::pg::Pg>().filter(notifications::user_id.eq(user));
        match p.status.as_deref() {
            Some("unread") => q = q.filter(notifications::read_at.is_null()),
            Some("read") => q = q.filter(notifications::read_at.is_not_null()),
            _ => {}
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: notifications::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(q.select(Notification::as_select()), notifications::created_at, d, notifications::id)
    })
}

pub fn list_audit(c: &mut PgConnection, scope: &Scope, p: &ListParams) -> AppResult<Page<AuditLog>> {
    p.check_range()?;
    let build = || {
        let mut q = audit_logs::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            let ids: Vec<Option<Uuid>> = ids.into_iter().map(Some).collect();
            q = q.filter(audit_logs::property_id.eq_any(ids));
        }
        if let Some(v) = p.property_id {
            q = q.filter(audit_logs::property_id.eq(v));
        }
        if let Some(v) = &p.entity_type {
            q = q.filter(audit_logs::entity_type.eq(v.clone()));
        }
        if let Some(v) = p.from {
            q = q.filter(audit_logs::created_at.ge(v.and_time(chrono::NaiveTime::MIN).and_utc()));
        }
        if let Some(v) = p.to.and_then(|d| d.succ_opt()) {
            q = q.filter(audit_logs::created_at.lt(v.and_time(chrono::NaiveTime::MIN).and_utc()));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: audit_logs::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(q.select(AuditLog::as_select()), audit_logs::created_at, d, audit_logs::id)
    })
}
