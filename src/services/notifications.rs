//! In-app notifications only; nothing is sent by email or SMS.
use chrono::{Days, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use super::today;
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

/// Inserts once per `(user, dedupe)`; returns whether a row was created.
pub fn send(
    c: &mut PgConnection,
    user: Uuid,
    kind: &str,
    title: &str,
    body: &str,
    entity: Option<(&str, Uuid)>,
    dedupe: &str,
) -> AppResult<bool> {
    let n = diesel::insert_into(notifications::table)
        .values(Notification {
            id: Uuid::new_v4(),
            user_id: user,
            kind: kind.into(),
            title: title.into(),
            body: body.into(),
            entity_type: entity.map(|e| e.0.into()),
            entity_id: entity.map(|e| e.1),
            dedupe_key: dedupe.into(),
            read_at: None,
            created_at: Utc::now(),
        })
        .on_conflict((notifications::user_id, notifications::dedupe_key))
        .do_nothing()
        .execute(c)?;
    Ok(n == 1)
}

fn tenant_user(c: &mut PgConnection, tenant: Uuid) -> AppResult<Option<Uuid>> {
    Ok(tenants::table.find(tenant).select(tenants::user_id).first(c)?)
}

/// Active staff holding one of the assignments on a property.
fn staff(c: &mut PgConnection, property: Uuid, relationships: &[&str]) -> AppResult<Vec<Uuid>> {
    Ok(property_assignments::table
        .inner_join(users::table)
        .filter(property_assignments::property_id.eq(property))
        .filter(property_assignments::relationship.eq_any(relationships.to_vec()))
        .filter(property_assignments::start_date.le(today()))
        .filter(property_assignments::end_date.is_null())
        .filter(users::status.eq("active"))
        .select(users::id)
        .distinct()
        .load(c)?)
}

/// Event notification for a tenant, if the tenant has a portal account.
pub fn to_tenant(
    c: &mut PgConnection,
    tenant: Uuid,
    kind: &str,
    title: &str,
    body: &str,
    entity: &str,
    id: Uuid,
) -> AppResult<()> {
    if let Some(user) = tenant_user(c, tenant)? {
        send(c, user, kind, title, body, Some((entity, id)), &format!("{kind}:{id}:{}", Uuid::new_v4()))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn to_staff(
    c: &mut PgConnection,
    property: Uuid,
    relationships: &[&str],
    kind: &str,
    title: &str,
    body: &str,
    entity: &str,
    id: Uuid,
) -> AppResult<()> {
    for user in staff(c, property, relationships)? {
        send(c, user, kind, title, body, Some((entity, id)), &format!("{kind}:{id}"))?;
    }
    Ok(())
}

/// Creates due reminders. Repeating the run creates nothing new.
pub fn run_reminders(c: &mut PgConnection) -> AppResult<usize> {
    c.transaction::<_, AppError, _>(|c| {
        let day = today();
        let plus = |n: u64| day.checked_add_days(Days::new(n)).unwrap_or(day);
        let mut created = 0;

        let expiring: Vec<Lease> = leases::table
            .filter(leases::status.eq("active"))
            .filter(leases::end_date.between(day, plus(60)))
            .select(Lease::as_select())
            .load(c)?;
        for lease in expiring {
            let left = (lease.end_date - day).num_days();
            let bucket = if left <= 7 {
                7
            } else if left <= 30 {
                30
            } else {
                60
            };
            let mut users = staff(c, lease.property_id, &["manager"])?;
            users.extend(tenant_user(c, lease.tenant_id)?);
            let body = format!("Lease {} expires on {}.", lease.lease_number, lease.end_date);
            for user in users {
                created += usize::from(send(
                    c,
                    user,
                    "lease_expiring",
                    "Lease expiring",
                    &body,
                    Some(("lease", lease.id)),
                    &format!("expiring:{}:{bucket}", lease.id),
                )?);
            }
        }

        let due: Vec<Invoice> = invoices::table
            .filter(invoices::status.eq_any(["open", "partially_paid"]))
            .filter(invoices::due_date.le(plus(3)))
            .select(Invoice::as_select())
            .load(c)?;
        for invoice in due {
            let overdue = invoice.due_date < day;
            let (kind, title) =
                if overdue { ("rent_overdue", "Payment overdue") } else { ("rent_due", "Payment due soon") };
            let mut users = if overdue { staff(c, invoice.property_id, &["manager", "finance"])? } else { Vec::new() };
            users.extend(tenant_user(c, invoice.tenant_id)?);
            let body = format!(
                "{} of {} is {} (due {}).",
                invoice.invoice_number,
                invoice.amount - invoice.amount_paid,
                if overdue { "overdue" } else { "due" },
                invoice.due_date
            );
            for user in users {
                created += usize::from(send(
                    c,
                    user,
                    kind,
                    title,
                    &body,
                    Some(("invoice", invoice.id)),
                    &format!("{kind}:{}", invoice.id),
                )?);
            }
        }

        let upcoming: Vec<Inspection> = inspections::table
            .filter(inspections::status.eq("scheduled"))
            .filter(inspections::scheduled_date.between(day, plus(3)))
            .select(Inspection::as_select())
            .load(c)?;
        for inspection in upcoming {
            let mut users = staff(c, inspection.property_id, &["manager"])?;
            users.extend(inspection.inspector_id);
            if let Some(lease) = inspection.lease_id {
                let tenant: Uuid = leases::table.find(lease).select(leases::tenant_id).first(c)?;
                users.extend(tenant_user(c, tenant)?);
            }
            let body = format!(
                "{} inspection on {}.",
                inspection.inspection_type.replace('_', "-"),
                inspection.scheduled_date
            );
            for user in users {
                created += usize::from(send(
                    c,
                    user,
                    "inspection_reminder",
                    "Inspection reminder",
                    &body,
                    Some(("inspection", inspection.id)),
                    &format!("inspection:{}", inspection.id),
                )?);
            }
        }
        Ok(created)
    })
}
