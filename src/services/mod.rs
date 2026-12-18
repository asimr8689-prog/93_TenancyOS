//! Business rules. Each mutating function runs inside one database transaction.
pub mod accounts;
pub mod finance;
pub mod inspections;
pub mod leases;
pub mod maintenance;
pub mod notifications;
pub mod properties;
pub mod reports;
pub mod schedule;
pub mod tenants;
pub mod vendors;

use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::auth::{AuthUser, Role};
use crate::errors::{AppError, AppResult};
use crate::models::AuditLog;
use crate::repositories::{portfolio, Scope};
use crate::schema::audit_logs;

/// Business dates are UTC calendar dates.
pub fn today() -> NaiveDate {
    Utc::now().date_naive()
}

/// Properties visible to a staff caller. Tenants and technicians get an empty set here:
/// their access is per record, never per property.
pub fn scope(c: &mut PgConnection, who: &AuthUser) -> AppResult<Scope> {
    match (who.role, who.role.assignment()) {
        (Role::Admin, _) => Ok(Scope::All),
        (_, Some(relationship)) => portfolio::scope_for_user(c, who.id, relationship),
        _ => Ok(Scope::Properties(Vec::new())),
    }
}

/// Rejects access to a property outside the caller's scope. Responds 404 rather than 403
/// so that identifiers belonging to other portfolios are not confirmed to exist.
pub fn ensure_property(c: &mut PgConnection, who: &AuthUser, property: Uuid, what: &'static str) -> AppResult<()> {
    if scope(c, who)?.contains(property) {
        Ok(())
    } else {
        Err(AppError::NotFound(what))
    }
}

pub fn audit(
    c: &mut PgConnection,
    actor: Option<Uuid>,
    action: &str,
    entity_type: &str,
    entity_id: Uuid,
    property_id: Option<Uuid>,
    detail: serde_json::Value,
) -> AppResult<()> {
    diesel::insert_into(audit_logs::table)
        .values(AuditLog {
            id: Uuid::new_v4(),
            actor_id: actor,
            action: action.into(),
            entity_type: entity_type.into(),
            entity_id: Some(entity_id),
            property_id,
            detail,
            created_at: Utc::now(),
        })
        .execute(c)?;
    Ok(())
}

/// Human-readable, collision-resistant document numbers such as `INV-3F9A1C07B2D4`.
pub fn number(prefix: &str) -> String {
    let hex = Uuid::new_v4().simple().to_string().to_uppercase();
    format!("{prefix}-{}", &hex[..12])
}

pub fn stale(current: i32, seen: i32) -> AppResult<()> {
    if current == seen {
        Ok(())
    } else {
        Err(AppError::Conflict(format!("Record was changed by someone else (current version {current})")))
    }
}
