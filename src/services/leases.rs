use chrono::{Months, NaiveDate, Utc};
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, finance, notifications, number, stale, tenants, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::requests::*;
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::{leasing, portfolio};
use crate::schema::*;

/// Statuses under which a lease occupies its unit, up to `terminated_on` or `end_date`.
pub const OCCUPYING: [&str; 4] = ["active", "expired", "terminated", "renewed"];
const MAX_TERM_MONTHS: u32 = 120;

/// Loads a lease the caller may read. Tenants see only their own non-draft leases.
pub fn visible(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Lease> {
    who.require(Permission::ViewLeases)?;
    let lease = leasing::lease(c, id)?;
    if who.role == Role::Tenant {
        let own = leasing::tenant_by_user(c, who.id)?.is_some_and(|t| t.id == lease.tenant_id);
        return if own && lease.status != "draft" { Ok(lease) } else { Err(AppError::NotFound("Lease")) };
    }
    ensure_property(c, who, lease.property_id, "Lease")?;
    Ok(lease)
}

/// Locks unit then lease (always in that order, to avoid deadlocks) for a change.
fn lock_for_change(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Lease> {
    who.require(Permission::ManageLeases)?;
    let found = leasing::lease(c, id)?;
    ensure_property(c, who, found.property_id, "Lease")?;
    portfolio::lock_unit(c, found.unit_id)?;
    leasing::lock_lease(c, id)
}

fn check_term(start: NaiveDate, end: NaiveDate) -> AppResult<()> {
    if end <= start {
        return Err(AppError::Unprocessable("end_date must be after start_date".into()));
    }
    if start.checked_add_months(Months::new(MAX_TERM_MONTHS)).is_some_and(|max| end > max) {
        return Err(AppError::Unprocessable("Lease term cannot exceed 10 years".into()));
    }
    Ok(())
}

fn ensure_free(c: &mut PgConnection, unit: Uuid, start: NaiveDate, end: NaiveDate, except: Uuid) -> AppResult<()> {
    let clash: i64 = leases::table
        .filter(leases::unit_id.eq(unit))
        .filter(leases::id.ne(except))
        .filter(leases::status.eq_any(OCCUPYING))
        .filter(leases::start_date.le(end))
        .filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("COALESCE(terminated_on, end_date) >= ")
                .bind::<diesel::sql_types::Date, _>(start),
        )
        .count()
        .get_result(c)?;
    if clash > 0 {
        return Err(AppError::Conflict("The unit already has a lease covering part of these dates".into()));
    }
    Ok(())
}

fn occupying_from(c: &mut PgConnection, unit: Uuid, day: NaiveDate) -> AppResult<Vec<NaiveDate>> {
    Ok(leases::table
        .filter(leases::unit_id.eq(unit))
        .filter(leases::status.eq_any(OCCUPYING))
        .filter(
            diesel::dsl::sql::<diesel::sql_types::Bool>("COALESCE(terminated_on, end_date) >= ")
                .bind::<diesel::sql_types::Date, _>(day),
        )
        .select(leases::start_date)
        .load(c)?)
}

pub fn has_current_or_future_lease(c: &mut PgConnection, unit: Uuid) -> AppResult<bool> {
    Ok(!occupying_from(c, unit, today())?.is_empty())
}

/// Derives a unit's occupied/reserved/available status from its leases.
pub fn sync_unit(c: &mut PgConnection, unit_id: Uuid) -> AppResult<()> {
    let unit = portfolio::lock_unit(c, unit_id)?;
    let day = today();
    let starts = occupying_from(c, unit_id, day)?;
    let status = if starts.iter().any(|s| *s <= day) {
        "occupied"
    } else if !starts.is_empty() {
        "reserved"
    } else if matches!(unit.status.as_str(), "occupied" | "reserved") {
        "available"
    } else {
        return Ok(());
    };
    if status != unit.status {
        diesel::update(units::table.find(unit_id))
            .set((units::status.eq(status), units::version.eq(units::version + 1)))
            .execute(c)?;
    }
    Ok(())
}

fn record(
    c: &mut PgConnection,
    lease: &Lease,
    action: &str,
    from: Option<&str>,
    detail: Option<String>,
    actor: Option<Uuid>,
) -> AppResult<()> {
    diesel::insert_into(lease_history::table)
        .values(LeaseEvent {
            id: Uuid::new_v4(),
            lease_id: lease.id,
            action: action.into(),
            from_status: from.map(Into::into),
            to_status: lease.status.clone(),
            detail,
            actor_id: actor,
            created_at: Utc::now(),
        })
        .execute(c)?;
    let info = json!({"lease_number": lease.lease_number, "status": lease.status});
    audit(c, actor, &format!("lease.{action}"), "lease", lease.id, Some(lease.property_id), info)
}

fn save(c: &mut PgConnection, lease: &mut Lease) -> AppResult<()> {
    lease.version += 1;
    diesel::update(leases::table.find(lease.id)).set(&*lease).execute(c)?;
    Ok(())
}

fn from_input(r: &LeaseInput, property: Uuid, actor: Uuid) -> Lease {
    Lease {
        id: Uuid::new_v4(),
        lease_number: number("LS"),
        property_id: property,
        unit_id: r.unit_id,
        tenant_id: r.tenant_id,
        start_date: r.start_date,
        end_date: r.end_date,
        rent_amount: r.rent_amount,
        payment_frequency: r.payment_frequency.as_str().into(),
        security_deposit: r.security_deposit,
        late_fee_type: r.late_fee_type.as_str().into(),
        late_fee_value: r.late_fee_value,
        grace_days: r.grace_days,
        status: "draft".into(),
        renewed_from: None,
        terminated_on: None,
        termination_reason: None,
        version: 1,
        created_by: actor,
        created_at: Utc::now(),
    }
}

fn check_input(c: &mut PgConnection, who: &AuthUser, r: &LeaseInput) -> AppResult<Uuid> {
    check_term(r.start_date, r.end_date)?;
    if r.late_fee_type == LateFeeType::Percent && r.late_fee_value > Decimal::from(100) {
        return Err(AppError::Unprocessable("A percentage late fee cannot exceed 100".into()));
    }
    let unit = portfolio::lock_unit(c, r.unit_id)?;
    ensure_property(c, who, unit.property_id, "Unit")?;
    if unit.status == "inactive" {
        return Err(AppError::Unprocessable("Unit is inactive".into()));
    }
    tenants::visible(c, who, r.tenant_id)?;
    ensure_free(c, r.unit_id, r.start_date, r.end_date, Uuid::nil())?;
    Ok(unit.property_id)
}

pub fn create(c: &mut PgConnection, who: &AuthUser, r: LeaseInput) -> AppResult<Lease> {
    who.require(Permission::ManageLeases)?;
    c.transaction(|c| {
        let property = check_input(c, who, &r)?;
        let lease = from_input(&r, property, who.id);
        diesel::insert_into(leases::table).values(&lease).execute(c)?;
        record(c, &lease, "created", None, None, Some(who.id))?;
        Ok(lease)
    })
}

pub fn update_draft(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: LeaseInput) -> AppResult<Lease> {
    who.require(Permission::ManageLeases)?;
    c.transaction(|c| {
        let old = leasing::lease(c, id)?;
        ensure_property(c, who, old.property_id, "Lease")?;
        let property = check_input(c, who, &r)?;
        let old = leasing::lock_lease(c, id)?;
        if old.status != "draft" {
            return Err(AppError::Conflict("Only draft leases can be edited".into()));
        }
        let mut lease = from_input(&r, property, old.created_by);
        (lease.id, lease.lease_number, lease.created_at, lease.version) =
            (old.id, old.lease_number, old.created_at, old.version);
        save(c, &mut lease)?;
        record(c, &lease, "updated", Some("draft"), None, Some(who.id))?;
        Ok(lease)
    })
}

/// Issues the rent schedule, marks the tenant resident and updates the unit.
fn start_lease(c: &mut PgConnection, who: &AuthUser, lease: &Lease) -> AppResult<()> {
    finance::generate_rent_invoices(c, lease)?;
    diesel::insert_into(tenant_properties::table)
        .values(TenantProperty {
            tenant_id: lease.tenant_id,
            property_id: lease.property_id,
            relationship: "resident".into(),
            since: lease.start_date,
        })
        .on_conflict((tenant_properties::tenant_id, tenant_properties::property_id))
        .do_update()
        .set(tenant_properties::relationship.eq("resident"))
        .execute(c)?;
    tenants::event(
        c,
        lease.tenant_id,
        Some(lease.property_id),
        "lease_activated",
        format!("Lease {} activated", lease.lease_number),
        Some(who.id),
    )?;
    sync_unit(c, lease.unit_id)?;
    notifications::to_tenant(
        c,
        lease.tenant_id,
        "lease_activated",
        "Lease activated",
        &format!("Your lease {} runs from {} to {}.", lease.lease_number, lease.start_date, lease.end_date),
        "lease",
        lease.id,
    )
}

pub fn activate(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: VersionOnly) -> AppResult<Lease> {
    c.transaction(|c| {
        let mut lease = lock_for_change(c, who, id)?;
        stale(lease.version, r.version)?;
        if lease.status != "draft" {
            return Err(AppError::Conflict(format!("A {} lease cannot be activated", lease.status)));
        }
        if lease.end_date < today() {
            return Err(AppError::Unprocessable("The lease term has already ended".into()));
        }
        let unit = portfolio::unit(c, lease.unit_id)?;
        if matches!(unit.status.as_str(), "maintenance" | "inactive") {
            return Err(AppError::Conflict(format!("Unit is marked {}", unit.status)));
        }
        ensure_free(c, lease.unit_id, lease.start_date, lease.end_date, lease.id)?;
        lease.status = "active".into();
        save(c, &mut lease)?;
        start_lease(c, who, &lease)?;
        record(c, &lease, "activated", Some("draft"), None, Some(who.id))?;
        Ok(lease)
    })
}

/// Creates and activates the follow-on lease; the held deposit moves with it.
pub fn renew(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: RenewLease) -> AppResult<Lease> {
    c.transaction(|c| {
        let mut old = lock_for_change(c, who, id)?;
        stale(old.version, r.version)?;
        let from = old.status.clone();
        if from != "active" && from != "expired" {
            return Err(AppError::Conflict(format!("A {from} lease cannot be renewed")));
        }
        let start = old.end_date.succ_opt().ok_or_else(|| AppError::Unprocessable("Invalid date".into()))?;
        check_term(start, r.end_date)?;
        if r.end_date < today() {
            return Err(AppError::Unprocessable("The renewed term would already be over".into()));
        }
        ensure_free(c, old.unit_id, start, r.end_date, old.id)?;
        let mut new = old.clone();
        new.id = Uuid::new_v4();
        new.lease_number = number("LS");
        new.start_date = start;
        new.end_date = r.end_date;
        new.rent_amount = r.rent_amount.unwrap_or(old.rent_amount);
        new.security_deposit = r.security_deposit.unwrap_or(old.security_deposit);
        new.status = "active".into();
        new.renewed_from = Some(old.id);
        new.version = 1;
        new.created_by = who.id;
        new.created_at = Utc::now();
        old.status = "renewed".into();
        save(c, &mut old)?;
        diesel::insert_into(leases::table).values(&new).execute(c)?;
        finance::transfer_deposit(c, who.id, &old, &new)?;
        start_lease(c, who, &new)?;
        record(c, &old, "renewed", Some(&from), Some(format!("Replaced by {}", new.lease_number)), Some(who.id))?;
        record(c, &new, "created_by_renewal", None, Some(format!("Renews {}", old.lease_number)), Some(who.id))?;
        Ok(new)
    })
}

pub fn terminate(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: TerminateLease) -> AppResult<Lease> {
    c.transaction(|c| {
        let mut lease = lock_for_change(c, who, id)?;
        stale(lease.version, r.version)?;
        if lease.status != "active" {
            return Err(AppError::Conflict(format!("A {} lease cannot be terminated", lease.status)));
        }
        if lease.start_date > today() {
            return Err(AppError::Unprocessable("The lease has not started; cancel it instead".into()));
        }
        if r.terminated_on < lease.start_date || r.terminated_on > lease.end_date {
            return Err(AppError::Unprocessable("terminated_on must fall within the lease term".into()));
        }
        finance::truncate_schedule(c, lease.id, r.terminated_on)?;
        lease.status = "terminated".into();
        lease.terminated_on = Some(r.terminated_on);
        lease.termination_reason = Some(r.reason.clone());
        save(c, &mut lease)?;
        sync_unit(c, lease.unit_id)?;
        tenants::event(
            c,
            lease.tenant_id,
            Some(lease.property_id),
            "lease_terminated",
            format!("Lease {} ends {}", lease.lease_number, r.terminated_on),
            Some(who.id),
        )?;
        record(c, &lease, "terminated", Some("active"), Some(r.reason), Some(who.id))?;
        notifications::to_tenant(
            c,
            lease.tenant_id,
            "lease_terminated",
            "Lease terminated",
            &format!("Lease {} ends on {}.", lease.lease_number, r.terminated_on),
            "lease",
            lease.id,
        )?;
        Ok(lease)
    })
}

/// Withdraws a draft, or an activated lease that has not started and has no payments.
pub fn cancel(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: VersionOnly) -> AppResult<Lease> {
    c.transaction(|c| {
        let mut lease = lock_for_change(c, who, id)?;
        stale(lease.version, r.version)?;
        let from = lease.status.clone();
        if from != "draft" && !(from == "active" && lease.start_date > today()) {
            return Err(AppError::Conflict("Only drafts and leases that have not started can be cancelled".into()));
        }
        finance::void_all(c, lease.id)?;
        let previous = lease.renewed_from.take();
        lease.status = "cancelled".into();
        save(c, &mut lease)?;
        if let Some(previous) = previous {
            let mut old = leasing::lock_lease(c, previous)?;
            finance::transfer_deposit(c, who.id, &lease, &old)?;
            old.status = if old.end_date < today() { "expired".into() } else { "active".into() };
            save(c, &mut old)?;
            record(c, &old, "renewal_cancelled", Some("renewed"), None, Some(who.id))?;
        }
        sync_unit(c, lease.unit_id)?;
        record(c, &lease, "cancelled", Some(&from), None, Some(who.id))?;
        Ok(lease)
    })
}

pub fn history(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Vec<LeaseEvent>> {
    visible(c, who, id)?;
    Ok(lease_history::table
        .filter(lease_history::lease_id.eq(id))
        .order((lease_history::created_at, lease_history::id))
        .select(LeaseEvent::as_select())
        .load(c)?)
}

pub fn documents(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Vec<LeaseDocument>> {
    visible(c, who, id)?;
    Ok(lease_documents::table
        .filter(lease_documents::lease_id.eq(id))
        .order(lease_documents::created_at)
        .select(LeaseDocument::as_select())
        .load(c)?)
}

pub fn add_document(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: CreateDocument) -> AppResult<LeaseDocument> {
    c.transaction(|c| {
        let lease = lock_for_change(c, who, id)?;
        let doc = LeaseDocument {
            id: Uuid::new_v4(),
            lease_id: id,
            document_type: r.document_type,
            filename: r.filename,
            content_type: r.content_type,
            size_bytes: r.size_bytes,
            storage_reference: r.storage_reference,
            uploaded_by: who.id,
            created_at: Utc::now(),
        };
        diesel::insert_into(lease_documents::table).values(&doc).execute(c)?;
        record(c, &lease, "document_added", Some(&lease.status), Some(doc.filename.clone()), Some(who.id))?;
        Ok(doc)
    })
}

/// Marks past-end leases expired and brings unit statuses up to date. Safe to repeat.
pub fn expire_due(c: &mut PgConnection) -> AppResult<usize> {
    c.transaction(|c| {
        let day = today();
        let due: Vec<(Uuid, Uuid)> = leases::table
            .filter(leases::status.eq("active"))
            .filter(leases::end_date.lt(day))
            .select((leases::id, leases::unit_id))
            .load(c)?;
        let mut count = 0;
        for (id, unit) in due {
            portfolio::lock_unit(c, unit)?;
            let mut lease = leasing::lock_lease(c, id)?;
            if lease.status != "active" || lease.end_date >= day {
                continue;
            }
            lease.status = "expired".into();
            save(c, &mut lease)?;
            record(c, &lease, "expired", Some("active"), None, None)?;
            tenants::event(
                c,
                lease.tenant_id,
                Some(lease.property_id),
                "lease_expired",
                format!("Lease {} expired", lease.lease_number),
                None,
            )?;
            count += 1;
        }
        let stale_units: Vec<Uuid> = units::table
            .filter(units::status.eq_any(["occupied", "reserved"]))
            .select(units::id)
            .order(units::id)
            .load(c)?;
        for unit in stale_units {
            sync_unit(c, unit)?;
        }
        diesel::sql_query(
            "UPDATE tenant_properties tp SET relationship = 'former' \
             WHERE tp.relationship = 'resident' AND NOT EXISTS (\
               SELECT 1 FROM leases l WHERE l.tenant_id = tp.tenant_id AND l.property_id = tp.property_id \
               AND l.status IN ('active','expired','terminated','renewed') \
               AND COALESCE(l.terminated_on, l.end_date) >= $1)",
        )
        .bind::<diesel::sql_types::Date, _>(day)
        .execute(c)?;
        Ok(count)
    })
}
