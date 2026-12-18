use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, scope, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::{leasing, system, Scope};
use crate::schema::*;

pub fn event(
    c: &mut PgConnection,
    tenant: Uuid,
    property: Option<Uuid>,
    kind: &str,
    detail: String,
    actor: Option<Uuid>,
) -> AppResult<()> {
    diesel::insert_into(tenant_events::table)
        .values(TenantEvent {
            id: Uuid::new_v4(),
            tenant_id: tenant,
            property_id: property,
            event_type: kind.into(),
            detail,
            actor_id: actor,
            created_at: Utc::now(),
        })
        .execute(c)?;
    Ok(())
}

/// Loads a tenant if the caller may see it: their own record, or one linked to a property in scope.
pub fn visible(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<(Tenant, Scope)> {
    let tenant = leasing::tenant(c, id)?;
    if who.role == Role::Tenant {
        return if tenant.user_id == Some(who.id) {
            Ok((tenant, Scope::All))
        } else {
            Err(AppError::NotFound("Tenant"))
        };
    }
    who.require(Permission::ViewTenants)?;
    let scope = scope(c, who)?;
    if matches!(scope, Scope::Properties(_)) && leasing::tenant_properties_of(c, id, &scope)?.is_empty() {
        return Err(AppError::NotFound("Tenant"));
    }
    Ok((tenant, scope))
}

pub fn get(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<TenantDetail> {
    let (tenant, scope) = visible(c, who, id)?;
    Ok(TenantDetail { properties: leasing::tenant_properties_of(c, id, &scope)?, tenant })
}

pub fn create(c: &mut PgConnection, who: &AuthUser, r: CreateTenant) -> AppResult<Tenant> {
    who.require(Permission::ManageTenants)?;
    c.transaction(|c| {
        ensure_property(c, who, r.property_id, "Property")?;
        crate::repositories::portfolio::property(c, r.property_id)?;
        let tenant = Tenant {
            id: Uuid::new_v4(),
            user_id: None,
            full_name: r.full_name.trim().into(),
            email: r.email.trim().to_lowercase(),
            phone: r.phone,
            emergency_name: r.emergency_name,
            emergency_phone: r.emergency_phone,
            emergency_relation: r.emergency_relation,
            verification_status: "unverified".into(),
            verification_note: None,
            created_at: Utc::now(),
        };
        diesel::insert_into(tenants::table).values(&tenant).execute(c)?;
        diesel::insert_into(tenant_properties::table)
            .values(TenantProperty {
                tenant_id: tenant.id,
                property_id: r.property_id,
                relationship: "applicant".into(),
                since: today(),
            })
            .execute(c)?;
        event(c, tenant.id, Some(r.property_id), "created", "Tenant profile created".into(), Some(who.id))?;
        audit(c, Some(who.id), "tenant.created", "tenant", tenant.id, Some(r.property_id), json!({}))?;
        Ok(tenant)
    })
}

/// Staff with `manage_tenants`, or the tenant editing their own contact details.
pub fn update(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: UpdateTenant) -> AppResult<Tenant> {
    if who.role != Role::Tenant {
        who.require(Permission::ManageTenants)?;
    }
    c.transaction(|c| {
        let (mut tenant, _) = visible(c, who, id)?;
        tenant.full_name = r.full_name.trim().into();
        tenant.email = r.email.trim().to_lowercase();
        tenant.phone = r.phone;
        tenant.emergency_name = r.emergency_name;
        tenant.emergency_phone = r.emergency_phone;
        tenant.emergency_relation = r.emergency_relation;
        diesel::update(tenants::table.find(id)).set(&tenant).execute(c)?;
        event(c, id, None, "updated", "Contact details updated".into(), Some(who.id))?;
        audit(c, Some(who.id), "tenant.updated", "tenant", id, None, json!({}))?;
        Ok(tenant)
    })
}

pub fn verify(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: VerifyTenant) -> AppResult<Tenant> {
    who.require(Permission::ManageTenants)?;
    c.transaction(|c| {
        let (mut tenant, _) = visible(c, who, id)?;
        tenant.verification_status = r.status.as_str().into();
        tenant.verification_note = r.note;
        diesel::update(tenants::table.find(id)).set(&tenant).execute(c)?;
        event(c, id, None, "verification", format!("Verification set to {}", r.status.as_str()), Some(who.id))?;
        audit(c, Some(who.id), "tenant.verification", "tenant", id, None, json!({"status": r.status.as_str()}))?;
        Ok(tenant)
    })
}

/// Links a tenant-role user account to a tenant record, granting that user portal access.
pub fn link_account(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: LinkAccount) -> AppResult<Tenant> {
    who.require(Permission::ManageTenants)?;
    c.transaction(|c| {
        let (mut tenant, _) = visible(c, who, id)?;
        if tenant.user_id.is_some() {
            return Err(AppError::Conflict("This tenant already has a linked account".into()));
        }
        let user = system::user_by_email(c, &r.email)?
            .filter(|u| u.role == "tenant" && u.status == "active")
            .ok_or_else(|| AppError::Unprocessable("No active tenant account with that email".into()))?;
        tenant.user_id = Some(user.id);
        diesel::update(tenants::table.find(id)).set(&tenant).execute(c)?;
        event(c, id, None, "account_linked", "Portal account linked".into(), Some(who.id))?;
        audit(c, Some(who.id), "tenant.account_linked", "tenant", id, None, json!({"user_id": user.id}))?;
        Ok(tenant)
    })
}

pub fn history(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Vec<TenantEvent>> {
    let (_, scope) = visible(c, who, id)?;
    let mut q = tenant_events::table.filter(tenant_events::tenant_id.eq(id)).into_boxed();
    if let Some(ids) = scope.ids() {
        let ids: Vec<Option<Uuid>> = ids.into_iter().map(Some).collect();
        q = q.filter(tenant_events::property_id.is_null().or(tenant_events::property_id.eq_any(ids)));
    }
    Ok(q.order(tenant_events::created_at).select(TenantEvent::as_select()).load(c)?)
}
