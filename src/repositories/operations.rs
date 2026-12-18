use diesel::prelude::*;
use uuid::Uuid;

use super::{order_by, paginate, Scope};
use crate::dto::common::{ListParams, Order, Page};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

pub fn request(c: &mut PgConnection, id: Uuid) -> AppResult<MaintenanceRequest> {
    maintenance_requests::table
        .find(id)
        .select(MaintenanceRequest::as_select())
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Maintenance request"))
}

pub fn lock_request(c: &mut PgConnection, id: Uuid) -> AppResult<MaintenanceRequest> {
    maintenance_requests::table
        .find(id)
        .select(MaintenanceRequest::as_select())
        .for_update()
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Maintenance request"))
}

pub fn work_order(c: &mut PgConnection, id: Uuid) -> AppResult<WorkOrder> {
    work_orders::table
        .find(id)
        .select(WorkOrder::as_select())
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Work order"))
}

pub fn inspection(c: &mut PgConnection, id: Uuid) -> AppResult<Inspection> {
    inspections::table
        .find(id)
        .select(Inspection::as_select())
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Inspection"))
}

pub fn damage(c: &mut PgConnection, id: Uuid) -> AppResult<DamageReport> {
    damage_reports::table
        .find(id)
        .select(DamageReport::as_select())
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Damage report"))
}

pub fn vendor(c: &mut PgConnection, id: Uuid) -> AppResult<Vendor> {
    vendors::table.find(id).select(Vendor::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Vendor"))
}

/// Who is asking for maintenance data.
pub enum Viewer {
    Staff(Scope),
    Tenant(Uuid),
    Technician(Uuid),
}

pub fn list_requests(c: &mut PgConnection, viewer: &Viewer, p: &ListParams) -> AppResult<Page<MaintenanceRequest>> {
    let key = p.sort_key("created_at");
    if !["created_at", "priority", "status"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = maintenance_requests::table.into_boxed::<diesel::pg::Pg>();
        match viewer {
            Viewer::Staff(scope) => {
                if let Some(ids) = scope.ids() {
                    q = q.filter(maintenance_requests::property_id.eq_any(ids));
                }
            }
            Viewer::Tenant(t) => q = q.filter(maintenance_requests::tenant_id.eq(*t)),
            Viewer::Technician(u) => {
                let mine = work_orders::table
                    .filter(work_orders::technician_id.eq(*u))
                    .filter(work_orders::status.ne("cancelled"))
                    .select(work_orders::request_id);
                q = q.filter(maintenance_requests::id.eq_any(mine));
            }
        }
        if let Some(v) = p.property_id {
            q = q.filter(maintenance_requests::property_id.eq(v));
        }
        if let Some(v) = p.unit_id {
            q = q.filter(maintenance_requests::unit_id.eq(v));
        }
        if let Some(v) = &p.status {
            q = q.filter(maintenance_requests::status.eq(v.clone()));
        }
        if let Some(v) = &p.priority {
            q = q.filter(maintenance_requests::priority.eq(v.clone()));
        }
        if let Some(v) = &p.category {
            q = q.filter(maintenance_requests::category.eq(v.clone()));
        }
        if let Some(l) = p.like() {
            q = q.filter(maintenance_requests::title.ilike(l.clone()).or(maintenance_requests::ticket_number.ilike(l)));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: maintenance_requests::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(MaintenanceRequest::as_select());
        // Priority sorts by urgency rather than alphabetically.
        let rank = diesel::dsl::sql::<diesel::sql_types::Integer>(
            "CASE priority WHEN 'low' THEN 1 WHEN 'medium' THEN 2 WHEN 'high' THEN 3 ELSE 4 END",
        );
        match key {
            "priority" => order_by!(q, rank, d, maintenance_requests::id),
            "status" => order_by!(q, maintenance_requests::status, d, maintenance_requests::id),
            _ => order_by!(q, maintenance_requests::created_at, d, maintenance_requests::id),
        }
    })
}

pub fn list_work_orders(c: &mut PgConnection, viewer: &Viewer, p: &ListParams) -> AppResult<Page<WorkOrder>> {
    let build = || {
        let mut q = work_orders::table.into_boxed::<diesel::pg::Pg>();
        match viewer {
            Viewer::Staff(scope) => {
                if let Some(ids) = scope.ids() {
                    q = q.filter(work_orders::property_id.eq_any(ids));
                }
            }
            Viewer::Technician(u) => q = q.filter(work_orders::technician_id.eq(*u)),
            // Work orders are internal; tenants follow progress on their request.
            Viewer::Tenant(_) => q = q.filter(work_orders::id.is_null()),
        }
        if let Some(v) = p.property_id {
            q = q.filter(work_orders::property_id.eq(v));
        }
        if let Some(v) = &p.status {
            q = q.filter(work_orders::status.eq(v.clone()));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: work_orders::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(q.select(WorkOrder::as_select()), work_orders::created_at, d, work_orders::id)
    })
}

pub fn list_inspections(
    c: &mut PgConnection,
    scope: &Scope,
    units_only: Option<Vec<Uuid>>,
    p: &ListParams,
) -> AppResult<Page<Inspection>> {
    p.check_range()?;
    let build = || {
        let mut q = inspections::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(inspections::property_id.eq_any(ids));
        }
        // Tenants see inspections attached to their own leases only.
        if let Some(leases) = &units_only {
            q = q.filter(inspections::lease_id.eq_any(leases.clone()));
        }
        if let Some(v) = p.property_id {
            q = q.filter(inspections::property_id.eq(v));
        }
        if let Some(v) = p.unit_id {
            q = q.filter(inspections::unit_id.eq(v));
        }
        if let Some(v) = &p.status {
            q = q.filter(inspections::status.eq(v.clone()));
        }
        if let Some(v) = p.from {
            q = q.filter(inspections::scheduled_date.ge(v));
        }
        if let Some(v) = p.to {
            q = q.filter(inspections::scheduled_date.le(v));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: inspections::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(q.select(Inspection::as_select()), inspections::scheduled_date, d, inspections::id)
    })
}

pub fn list_vendors(c: &mut PgConnection, p: &ListParams) -> AppResult<Page<Vendor>> {
    let build = || {
        let mut q = vendors::table.into_boxed::<diesel::pg::Pg>();
        if let Some(v) = &p.status {
            q = q.filter(vendors::status.eq(v.clone()));
        }
        if let Some(v) = &p.category {
            let with = vendor_services::table
                .filter(vendor_services::category.eq(v.clone()))
                .select(vendor_services::vendor_id);
            q = q.filter(vendors::id.eq_any(with));
        }
        if let Some(l) = p.like() {
            q = q.filter(vendors::name.ilike(l));
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: vendors::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(q.select(Vendor::as_select()), vendors::name, d, vendors::id)
    })
}
