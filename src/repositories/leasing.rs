use diesel::prelude::*;
use uuid::Uuid;

use super::{order_by, paginate, Scope};
use crate::dto::common::{ListParams, Order, Page};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

pub fn tenant(c: &mut PgConnection, id: Uuid) -> AppResult<Tenant> {
    tenants::table.find(id).select(Tenant::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Tenant"))
}

pub fn tenant_by_user(c: &mut PgConnection, user: Uuid) -> AppResult<Option<Tenant>> {
    Ok(tenants::table.filter(tenants::user_id.eq(user)).select(Tenant::as_select()).first(c).optional()?)
}

pub fn tenant_properties_of(c: &mut PgConnection, id: Uuid, scope: &Scope) -> AppResult<Vec<TenantProperty>> {
    let mut q = tenant_properties::table.filter(tenant_properties::tenant_id.eq(id)).into_boxed();
    if let Some(ids) = scope.ids() {
        q = q.filter(tenant_properties::property_id.eq_any(ids));
    }
    Ok(q.select(TenantProperty::as_select()).load(c)?)
}

pub fn list_tenants(c: &mut PgConnection, scope: &Scope, p: &ListParams) -> AppResult<Page<Tenant>> {
    let key = p.sort_key("full_name");
    if !["full_name", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = tenants::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            let visible = tenant_properties::table
                .filter(tenant_properties::property_id.eq_any(ids))
                .select(tenant_properties::tenant_id);
            q = q.filter(tenants::id.eq_any(visible));
        }
        if let Some(pid) = p.property_id {
            let at = tenant_properties::table
                .filter(tenant_properties::property_id.eq(pid))
                .select(tenant_properties::tenant_id);
            q = q.filter(tenants::id.eq_any(at));
        }
        if let Some(s) = &p.status {
            q = q.filter(tenants::verification_status.eq(s.clone()));
        }
        if let Some(l) = p.like() {
            q = q.filter(tenants::full_name.ilike(l.clone()).or(tenants::email.ilike(l)));
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: tenants::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Tenant::as_select());
        match key {
            "created_at" => order_by!(q, tenants::created_at, d, tenants::id),
            _ => order_by!(q, tenants::full_name, d, tenants::id),
        }
    })
}

pub fn lease(c: &mut PgConnection, id: Uuid) -> AppResult<Lease> {
    leases::table.find(id).select(Lease::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Lease"))
}

pub fn lock_lease(c: &mut PgConnection, id: Uuid) -> AppResult<Lease> {
    leases::table
        .find(id)
        .select(Lease::as_select())
        .for_update()
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Lease"))
}

/// `tenant` restricts the result to one tenant's own leases.
pub fn list_leases(
    c: &mut PgConnection,
    scope: &Scope,
    tenant: Option<Uuid>,
    p: &ListParams,
) -> AppResult<Page<Lease>> {
    p.check_range()?;
    let key = p.sort_key("start_date");
    if !["start_date", "end_date", "rent_amount", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = leases::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(leases::property_id.eq_any(ids));
        }
        if let Some(t) = tenant {
            q = q.filter(leases::tenant_id.eq(t)).filter(leases::status.ne("draft"));
        }
        if let Some(v) = p.tenant_id {
            q = q.filter(leases::tenant_id.eq(v));
        }
        if let Some(v) = p.property_id {
            q = q.filter(leases::property_id.eq(v));
        }
        if let Some(v) = p.unit_id {
            q = q.filter(leases::unit_id.eq(v));
        }
        if let Some(s) = &p.status {
            q = q.filter(leases::status.eq(s.clone()));
        }
        if let Some(v) = p.from {
            q = q.filter(leases::end_date.ge(v));
        }
        if let Some(v) = p.to {
            q = q.filter(leases::end_date.le(v));
        }
        if let Some(l) = p.like() {
            q = q.filter(leases::lease_number.ilike(l));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: leases::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Lease::as_select());
        match key {
            "end_date" => order_by!(q, leases::end_date, d, leases::id),
            "rent_amount" => order_by!(q, leases::rent_amount, d, leases::id),
            "created_at" => order_by!(q, leases::created_at, d, leases::id),
            _ => order_by!(q, leases::start_date, d, leases::id),
        }
    })
}
