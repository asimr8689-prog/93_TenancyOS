use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, notifications, number, scope, stale, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::operations::{self, Viewer};
use crate::repositories::{leasing, portfolio, system};
use crate::schema::*;

pub fn viewer(c: &mut PgConnection, who: &AuthUser) -> AppResult<Viewer> {
    who.require(Permission::ViewMaintenance)?;
    Ok(match who.role {
        Role::Tenant => Viewer::Tenant(leasing::tenant_by_user(c, who.id)?.map(|t| t.id).unwrap_or_else(Uuid::nil)),
        Role::Technician => Viewer::Technician(who.id),
        _ => Viewer::Staff(scope(c, who)?),
    })
}

fn is_assigned(c: &mut PgConnection, technician: Uuid, request: Uuid) -> AppResult<bool> {
    let n: i64 = work_orders::table
        .filter(work_orders::request_id.eq(request))
        .filter(work_orders::technician_id.eq(technician))
        .filter(work_orders::status.ne("cancelled"))
        .count()
        .get_result(c)?;
    Ok(n > 0)
}

fn ensure_visible(c: &mut PgConnection, who: &AuthUser, r: &MaintenanceRequest) -> AppResult<()> {
    let ok = match viewer(c, who)? {
        Viewer::Staff(scope) => scope.contains(r.property_id),
        Viewer::Tenant(t) => r.tenant_id == Some(t),
        Viewer::Technician(u) => is_assigned(c, u, r.id)?,
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::NotFound("Maintenance request"))
    }
}

fn log(
    c: &mut PgConnection,
    r: &MaintenanceRequest,
    from: Option<&str>,
    note: Option<String>,
    actor: Uuid,
) -> AppResult<()> {
    diesel::insert_into(maintenance_updates::table)
        .values(MaintenanceUpdate {
            id: Uuid::new_v4(),
            request_id: r.id,
            actor_id: actor,
            from_status: from.map(Into::into),
            to_status: r.status.clone(),
            note,
            created_at: Utc::now(),
        })
        .execute(c)?;
    if let Some(tenant) = r.tenant_id {
        notifications::to_tenant(
            c,
            tenant,
            "maintenance_status",
            "Maintenance update",
            &format!("{} is now {}.", r.ticket_number, r.status.replace('_', " ")),
            "maintenance_request",
            r.id,
        )?;
    }
    audit(
        c,
        Some(actor),
        "maintenance.status",
        "maintenance_request",
        r.id,
        Some(r.property_id),
        json!({"from": from, "to": r.status}),
    )
}

fn save(c: &mut PgConnection, r: &mut MaintenanceRequest) -> AppResult<()> {
    r.version += 1;
    diesel::update(maintenance_requests::table.find(r.id)).set(&*r).execute(c)?;
    Ok(())
}

pub fn create(c: &mut PgConnection, who: &AuthUser, r: CreateMaintenance) -> AppResult<MaintenanceRequest> {
    who.require(Permission::CreateMaintenance)?;
    c.transaction(|c| {
        let unit = portfolio::unit(c, r.unit_id)?;
        let day = today();
        // Tenants may only report problems for a unit they currently rent.
        let tenant_id = if who.role == Role::Tenant {
            let tenant = leasing::tenant_by_user(c, who.id)?.ok_or(AppError::NotFound("Unit"))?;
            let current: i64 = leases::table
                .filter(leases::tenant_id.eq(tenant.id))
                .filter(leases::unit_id.eq(unit.id))
                .filter(leases::status.eq_any(super::leases::OCCUPYING))
                .filter(leases::start_date.le(day))
                .filter(
                    diesel::dsl::sql::<diesel::sql_types::Bool>("COALESCE(terminated_on, end_date) >= ")
                        .bind::<diesel::sql_types::Date, _>(day),
                )
                .count()
                .get_result(c)?;
            if current == 0 {
                return Err(AppError::NotFound("Unit"));
            }
            Some(tenant.id)
        } else {
            ensure_property(c, who, unit.property_id, "Unit")?;
            leases::table
                .filter(leases::unit_id.eq(unit.id))
                .filter(leases::status.eq("active"))
                .filter(leases::start_date.le(day))
                .select(leases::tenant_id)
                .first(c)
                .optional()?
        };
        let row = MaintenanceRequest {
            id: Uuid::new_v4(),
            ticket_number: number("MR"),
            property_id: unit.property_id,
            unit_id: unit.id,
            tenant_id,
            requested_by: who.id,
            category: r.category.as_str().into(),
            priority: r.priority.as_str().into(),
            title: r.title,
            description: r.description,
            status: "submitted".into(),
            confirmed_at: None,
            confirmation_note: None,
            version: 1,
            created_at: Utc::now(),
        };
        diesel::insert_into(maintenance_requests::table).values(&row).execute(c)?;
        log(c, &row, None, None, who.id)?;
        notifications::to_staff(
            c,
            row.property_id,
            &["manager", "maintenance"],
            "maintenance_new",
            "New maintenance request",
            &format!("{} ({}): {}", row.ticket_number, row.priority, row.title),
            "maintenance_request",
            row.id,
        )?;
        Ok(row)
    })
}

pub fn get(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<WorkOrderList> {
    let request = operations::request(c, id)?;
    ensure_visible(c, who, &request)?;
    let mut work_orders: Vec<WorkOrder> = work_orders::table
        .filter(work_orders::request_id.eq(id))
        .order(work_orders::created_at)
        .select(WorkOrder::as_select())
        .load(c)?;
    // Costs and contractor details are internal.
    if who.role == Role::Tenant {
        work_orders.clear();
    } else if who.role == Role::Technician {
        work_orders.retain(|w| w.technician_id == Some(who.id));
    }
    let updates = maintenance_updates::table
        .filter(maintenance_updates::request_id.eq(id))
        .order((maintenance_updates::created_at, maintenance_updates::id))
        .select(MaintenanceUpdate::as_select())
        .load(c)?;
    let unit = portfolio::unit(c, request.unit_id)?;
    let property = portfolio::property(c, request.property_id)?;
    let location = Location {
        property_name: property.name,
        address_line: property.address_line,
        city: property.city,
        unit_number: unit.unit_number,
    };
    Ok(WorkOrderList { request, location, work_orders, updates })
}

/// Active technicians, for the assignment picker.
pub fn technicians(c: &mut PgConnection, who: &AuthUser) -> AppResult<Vec<Technician>> {
    who.require(Permission::ManageMaintenance)?;
    let rows: Vec<(Uuid, String, Option<String>)> = users::table
        .filter(users::role.eq("technician"))
        .filter(users::status.eq("active"))
        .order(users::full_name)
        .select((users::id, users::full_name, users::phone))
        .load(c)?;
    Ok(rows.into_iter().map(|(id, full_name, phone)| Technician { id, full_name, phone }).collect())
}

fn manageable(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<MaintenanceRequest> {
    who.require(Permission::ManageMaintenance)?;
    let r = operations::lock_request(c, id)?;
    ensure_property(c, who, r.property_id, "Maintenance request")?;
    Ok(r)
}

pub fn triage(c: &mut PgConnection, who: &AuthUser, id: Uuid, input: Triage) -> AppResult<MaintenanceRequest> {
    c.transaction(|c| {
        let mut r = manageable(c, who, id)?;
        stale(r.version, input.version)?;
        if !matches!(r.status.as_str(), "submitted" | "triaged") {
            return Err(AppError::Conflict(format!("A {} request cannot be triaged", r.status)));
        }
        let from = r.status.clone();
        r.category = input.category.as_str().into();
        r.priority = input.priority.as_str().into();
        r.status = "triaged".into();
        save(c, &mut r)?;
        log(c, &r, Some(&from), None, who.id)?;
        Ok(r)
    })
}

pub fn close(c: &mut PgConnection, who: &AuthUser, id: Uuid, input: CloseRequest) -> AppResult<MaintenanceRequest> {
    c.transaction(|c| {
        let mut r = operations::lock_request(c, id)?;
        ensure_visible(c, who, &r)?;
        // A tenant may withdraw their own request before work is assigned.
        let tenant_withdrawal = who.role == Role::Tenant
            && input.action == CloseAction::Cancel
            && matches!(r.status.as_str(), "submitted" | "triaged");
        if !tenant_withdrawal {
            who.require(Permission::ManageMaintenance)?;
        }
        if !matches!(r.status.as_str(), "submitted" | "triaged") {
            return Err(AppError::Conflict(
                "Cancel the open work order first, or the request is already closed".into(),
            ));
        }
        let from = r.status.clone();
        r.status = match input.action {
            CloseAction::Cancel => "cancelled",
            CloseAction::Reject => "rejected",
        }
        .into();
        save(c, &mut r)?;
        log(c, &r, Some(&from), Some(input.reason), who.id)?;
        Ok(r)
    })
}

pub fn create_work_order(
    c: &mut PgConnection,
    who: &AuthUser,
    id: Uuid,
    input: CreateWorkOrder,
) -> AppResult<WorkOrder> {
    c.transaction(|c| {
        let mut r = manageable(c, who, id)?;
        if !matches!(r.status.as_str(), "submitted" | "triaged") {
            return Err(AppError::Conflict(format!("A {} request cannot take a new work order", r.status)));
        }
        if input.technician_id.is_none() && input.vendor_id.is_none() {
            return Err(AppError::Unprocessable("Assign a technician, a vendor or both".into()));
        }
        if let Some(t) = input.technician_id {
            let user = system::user(c, t)?;
            if user.role != "technician" || user.status != "active" {
                return Err(AppError::Unprocessable("technician_id must be an active maintenance technician".into()));
            }
        }
        if let Some(v) = input.vendor_id {
            if operations::vendor(c, v)?.status != "active" {
                return Err(AppError::Unprocessable("Vendor is inactive".into()));
            }
        }
        let order = WorkOrder {
            id: Uuid::new_v4(),
            order_number: number("WO"),
            request_id: id,
            property_id: r.property_id,
            technician_id: input.technician_id,
            vendor_id: input.vendor_id,
            status: "assigned".into(),
            instructions: input.instructions,
            scheduled_for: input.scheduled_for,
            estimated_cost: input.estimated_cost,
            actual_cost: None,
            started_at: None,
            completed_at: None,
            created_at: Utc::now(),
        };
        diesel::insert_into(work_orders::table).values(&order).execute(c)?;
        let from = r.status.clone();
        r.status = "assigned".into();
        save(c, &mut r)?;
        log(c, &r, Some(&from), Some(format!("Work order {}", order.order_number)), who.id)?;
        audit(
            c,
            Some(who.id),
            "work_order.assigned",
            "work_order",
            order.id,
            Some(order.property_id),
            json!({"technician_id": order.technician_id, "vendor_id": order.vendor_id}),
        )?;
        if let Some(t) = order.technician_id {
            notifications::send(
                c,
                t,
                "work_assigned",
                "Work order assigned",
                &format!("{}: {}", order.order_number, r.title),
                Some(("work_order", order.id)),
                &format!("assigned:{}", order.id),
            )?;
        }
        Ok(order)
    })
}

/// Work order state machine; returns the new work order and request statuses.
pub fn transition(status: &str, action: WorkAction) -> Option<(&'static str, &'static str)> {
    use WorkAction::*;
    Some(match (status, action) {
        ("assigned", Start) => ("in_progress", "in_progress"),
        ("in_progress", Hold) => ("on_hold", "on_hold"),
        ("on_hold", Resume) => ("in_progress", "in_progress"),
        ("in_progress", Complete) => ("completed", "completed"),
        ("assigned" | "in_progress" | "on_hold", Cancel) => ("cancelled", "triaged"),
        _ => return None,
    })
}

pub fn progress(c: &mut PgConnection, who: &AuthUser, id: Uuid, input: WorkOrderStatus) -> AppResult<WorkOrder> {
    who.require(Permission::ProgressWorkOrders)?;
    c.transaction(|c| {
        let found = operations::work_order(c, id)?;
        let mut request = operations::lock_request(c, found.request_id)?;
        let mut order = operations::work_order(c, id)?;
        if who.role == Role::Technician {
            if order.technician_id != Some(who.id) {
                return Err(AppError::NotFound("Work order"));
            }
            if input.action == WorkAction::Cancel {
                return Err(AppError::Forbidden);
            }
        } else {
            ensure_property(c, who, order.property_id, "Work order")?;
        }
        let (next, request_status) = transition(&order.status, input.action).ok_or_else(|| {
            AppError::Conflict(format!("Cannot {} a {} work order", input.action.as_str(), order.status))
        })?;
        order.status = next.into();
        match input.action {
            WorkAction::Start => order.started_at = Some(Utc::now()),
            WorkAction::Complete => {
                order.actual_cost = Some(
                    input
                        .actual_cost
                        .ok_or_else(|| AppError::Unprocessable("actual_cost is required to complete".into()))?,
                );
                order.completed_at = Some(Utc::now());
            }
            _ => {}
        }
        diesel::update(work_orders::table.find(id)).set(&order).execute(c)?;
        if let (WorkAction::Complete, Some(vendor), Some(amount)) = (input.action, order.vendor_id, order.actual_cost) {
            diesel::insert_into(vendor_costs::table)
                .values(VendorCost {
                    id: Uuid::new_v4(),
                    vendor_id: vendor,
                    property_id: order.property_id,
                    work_order_id: Some(order.id),
                    description: format!("{}: {}", order.order_number, request.title),
                    amount,
                    incurred_on: today(),
                })
                .execute(c)?;
        }
        let from = request.status.clone();
        request.status = request_status.into();
        save(c, &mut request)?;
        log(c, &request, Some(&from), input.note, who.id)?;
        audit(
            c,
            Some(who.id),
            "work_order.status",
            "work_order",
            id,
            Some(order.property_id),
            json!({"to": order.status}),
        )?;
        Ok(order)
    })
}

/// The tenant (or a manager) accepts completed work, or sends it back to triage.
pub fn confirm(
    c: &mut PgConnection,
    who: &AuthUser,
    id: Uuid,
    input: ConfirmCompletion,
) -> AppResult<MaintenanceRequest> {
    c.transaction(|c| {
        let mut r = operations::lock_request(c, id)?;
        ensure_visible(c, who, &r)?;
        if who.role != Role::Tenant {
            who.require(Permission::ManageMaintenance)?;
        }
        if r.status != "completed" {
            return Err(AppError::Conflict("Only completed work can be confirmed".into()));
        }
        if input.satisfied {
            r.status = "confirmed".into();
            r.confirmed_at = Some(Utc::now());
            r.confirmation_note = input.note.clone();
        } else {
            r.status = "triaged".into();
        }
        save(c, &mut r)?;
        log(c, &r, Some("completed"), input.note, who.id)?;
        Ok(r)
    })
}
