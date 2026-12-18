use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, finance, notifications, scope, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::{leasing, operations, portfolio, system, Scope};
use crate::schema::*;

/// Default checklist copied onto each new inspection.
pub const CHECKLIST: [(&str, &str); 10] = [
    ("Entrance", "Door and locks"),
    ("Living area", "Walls and paint"),
    ("Living area", "Flooring"),
    ("Kitchen", "Appliances"),
    ("Kitchen", "Sink and plumbing"),
    ("Bathroom", "Fixtures"),
    ("Bathroom", "Ventilation"),
    ("Bedrooms", "Windows"),
    ("Utilities", "Electrical outlets"),
    ("Safety", "Smoke detector"),
];

/// List filter: staff by property scope, tenants by their own leases.
pub fn view_filter(c: &mut PgConnection, who: &AuthUser) -> AppResult<(Scope, Option<Vec<Uuid>>)> {
    who.require(Permission::ViewInspections)?;
    if who.role == Role::Tenant {
        let own = leasing::tenant_by_user(c, who.id)?.map(|t| t.id).unwrap_or_else(Uuid::nil);
        let ids = leases::table.filter(leases::tenant_id.eq(own)).select(leases::id).load(c)?;
        return Ok((Scope::All, Some(ids)));
    }
    Ok((scope(c, who)?, None))
}

fn visible(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Inspection> {
    let row = operations::inspection(c, id)?;
    let (scope, leases) = view_filter(c, who)?;
    let own = leases.is_none_or(|l| row.lease_id.is_some_and(|id| l.contains(&id)));
    if scope.contains(row.property_id) && own {
        Ok(row)
    } else {
        Err(AppError::NotFound("Inspection"))
    }
}

pub fn get(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<InspectionDetail> {
    let inspection = visible(c, who, id)?;
    Ok(InspectionDetail {
        items: inspection_items::table
            .filter(inspection_items::inspection_id.eq(id))
            .order((inspection_items::area, inspection_items::item))
            .select(InspectionItem::as_select())
            .load(c)?,
        damages: damage_reports::table
            .filter(damage_reports::inspection_id.eq(id))
            .order(damage_reports::created_at)
            .select(DamageReport::as_select())
            .load(c)?,
        inspection,
    })
}

pub fn create(c: &mut PgConnection, who: &AuthUser, r: CreateInspection) -> AppResult<InspectionDetail> {
    who.require(Permission::ManageInspections)?;
    c.transaction(|c| {
        let unit = portfolio::unit(c, r.unit_id)?;
        ensure_property(c, who, unit.property_id, "Unit")?;
        if let Some(lease) = r.lease_id {
            if leasing::lease(c, lease)?.unit_id != unit.id {
                return Err(AppError::Unprocessable("The lease is for a different unit".into()));
            }
        } else if r.inspection_type != InspectionType::Routine {
            return Err(AppError::Unprocessable("Move-in and move-out inspections need a lease_id".into()));
        }
        if r.scheduled_date < today() {
            return Err(AppError::Unprocessable("scheduled_date cannot be in the past".into()));
        }
        if let Some(i) = r.inspector_id {
            let user = system::user(c, i)?;
            if !matches!(user.role.as_str(), "admin" | "manager" | "coordinator") || user.status != "active" {
                return Err(AppError::Unprocessable("inspector_id must be an active manager or coordinator".into()));
            }
            let inspector = AuthUser {
                id: user.id,
                role: Role::parse(&user.role).ok_or(AppError::Forbidden)?,
                session_id: Uuid::nil(),
            };
            if !scope(c, &inspector)?.contains(unit.property_id) {
                return Err(AppError::Unprocessable("The inspector is not assigned to this property".into()));
            }
        }
        let row = Inspection {
            id: Uuid::new_v4(),
            property_id: unit.property_id,
            unit_id: unit.id,
            lease_id: r.lease_id,
            inspection_type: r.inspection_type.as_str().into(),
            scheduled_date: r.scheduled_date,
            status: "scheduled".into(),
            inspector_id: r.inspector_id.or(Some(who.id)),
            overall_condition: None,
            notes: None,
            completed_at: None,
            created_at: Utc::now(),
        };
        diesel::insert_into(inspections::table).values(&row).execute(c)?;
        let items: Vec<InspectionItem> = CHECKLIST
            .iter()
            .map(|(area, item)| InspectionItem {
                id: Uuid::new_v4(),
                inspection_id: row.id,
                area: (*area).into(),
                item: (*item).into(),
                condition: None,
                notes: None,
            })
            .collect();
        diesel::insert_into(inspection_items::table).values(&items).execute(c)?;
        audit(
            c,
            Some(who.id),
            "inspection.scheduled",
            "inspection",
            row.id,
            Some(row.property_id),
            json!({"type": row.inspection_type}),
        )?;
        get(c, who, row.id)
    })
}

fn open_for_change(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Inspection> {
    who.require(Permission::ManageInspections)?;
    let row: Inspection = inspections::table
        .find(id)
        .select(Inspection::as_select())
        .for_update()
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Inspection"))?;
    ensure_property(c, who, row.property_id, "Inspection")?;
    Ok(row)
}

fn scheduled(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Inspection> {
    let row = open_for_change(c, who, id)?;
    if row.status != "scheduled" {
        return Err(AppError::Conflict(format!("Inspection is already {}", row.status)));
    }
    Ok(row)
}

/// Records conditions; entries matching an existing area and item are overwritten.
pub fn record_items(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: RecordItems) -> AppResult<InspectionDetail> {
    c.transaction(|c| {
        scheduled(c, who, id)?;
        for entry in r.items {
            let row = InspectionItem {
                id: Uuid::new_v4(),
                inspection_id: id,
                area: entry.area.trim().into(),
                item: entry.item.trim().into(),
                condition: Some(entry.condition.as_str().into()),
                notes: entry.notes,
            };
            diesel::insert_into(inspection_items::table)
                .values(&row)
                .on_conflict((inspection_items::inspection_id, inspection_items::area, inspection_items::item))
                .do_update()
                .set((inspection_items::condition.eq(&row.condition), inspection_items::notes.eq(&row.notes)))
                .execute(c)?;
        }
        get(c, who, id)
    })
}

pub fn complete(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: CompleteInspection) -> AppResult<Inspection> {
    c.transaction(|c| {
        let mut row = scheduled(c, who, id)?;
        let blank: i64 = inspection_items::table
            .filter(inspection_items::inspection_id.eq(id))
            .filter(inspection_items::condition.is_null())
            .count()
            .get_result(c)?;
        if blank > 0 {
            return Err(AppError::Unprocessable(format!("{blank} checklist items have no condition yet")));
        }
        row.status = "completed".into();
        row.overall_condition = Some(r.overall_condition.as_str().into());
        row.notes = r.notes;
        row.completed_at = Some(Utc::now());
        diesel::update(inspections::table.find(id)).set(&row).execute(c)?;
        audit(
            c,
            Some(who.id),
            "inspection.completed",
            "inspection",
            id,
            Some(row.property_id),
            json!({"condition": row.overall_condition}),
        )?;
        Ok(row)
    })
}

pub fn cancel(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Inspection> {
    c.transaction(|c| {
        let mut row = scheduled(c, who, id)?;
        row.status = "cancelled".into();
        diesel::update(inspections::table.find(id)).set(&row).execute(c)?;
        audit(c, Some(who.id), "inspection.cancelled", "inspection", id, Some(row.property_id), json!({}))?;
        Ok(row)
    })
}

pub fn report_damage(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: CreateDamage) -> AppResult<DamageReport> {
    c.transaction(|c| {
        let inspection = open_for_change(c, who, id)?;
        if inspection.status == "cancelled" {
            return Err(AppError::Conflict("Inspection was cancelled".into()));
        }
        let row = DamageReport {
            id: Uuid::new_v4(),
            inspection_id: id,
            property_id: inspection.property_id,
            description: r.description,
            severity: r.severity.as_str().into(),
            estimated_cost: r.estimated_cost,
            status: "reported".into(),
            created_at: Utc::now(),
        };
        diesel::insert_into(damage_reports::table).values(&row).execute(c)?;
        audit(
            c,
            Some(who.id),
            "damage.reported",
            "damage_report",
            row.id,
            Some(row.property_id),
            json!({"severity": row.severity}),
        )?;
        notifications::to_staff(
            c,
            row.property_id,
            &["manager", "finance"],
            "damage_reported",
            "Damage reported",
            &row.description,
            "damage_report",
            row.id,
        )?;
        Ok(row)
    })
}

fn open_damage(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<DamageReport> {
    let row: DamageReport = damage_reports::table
        .find(id)
        .select(DamageReport::as_select())
        .for_update()
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Damage report"))?;
    ensure_property(c, who, row.property_id, "Damage report")?;
    if row.status != "reported" {
        return Err(AppError::Conflict(format!("Damage report is already {}", row.status)));
    }
    Ok(row)
}

fn set_damage_status(
    c: &mut PgConnection,
    who: &AuthUser,
    mut row: DamageReport,
    status: &str,
) -> AppResult<DamageReport> {
    row.status = status.into();
    diesel::update(damage_reports::table.find(row.id)).set(&row).execute(c)?;
    audit(c, Some(who.id), &format!("damage.{status}"), "damage_report", row.id, Some(row.property_id), json!({}))?;
    Ok(row)
}

pub fn resolve_damage(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: ResolveDamage) -> AppResult<DamageReport> {
    who.require(Permission::ManageInspections)?;
    c.transaction(|c| {
        let row = open_damage(c, who, id)?;
        set_damage_status(c, who, row, r.status.as_str())
    })
}

/// Deducts a damage cost from the lease's security deposit.
pub fn charge_damage(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: ChargeDamage) -> AppResult<DamageReport> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let row = open_damage(c, who, id)?;
        let lease_id = operations::inspection(c, row.inspection_id)?
            .lease_id
            .ok_or_else(|| AppError::Unprocessable("The inspection is not linked to a lease".into()))?;
        let lease = leasing::lock_lease(c, lease_id)?;
        finance::post_deposit(
            c,
            who.id,
            &lease,
            DepositKind::Deduction,
            r.amount,
            format!("Damage: {}", row.description),
            None,
            Some(row.id),
        )?;
        set_damage_status(c, who, row, "charged")
    })
}
