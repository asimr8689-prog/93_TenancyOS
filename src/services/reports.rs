//! Reports are computed over the caller's property scope. Money is never summed across
//! currencies.
use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Days, NaiveDate};
use diesel::prelude::*;
use rust_decimal::Decimal;
use uuid::Uuid;

use super::{finance, leases::OCCUPYING, schedule, scope, today};
use crate::auth::{AuthUser, Permission};
use crate::dto::{common::ListParams, responses::*};
use crate::errors::AppResult;
use crate::models::*;
use crate::schema::*;

/// Properties in scope, optionally narrowed by `property_id`.
fn in_scope(c: &mut PgConnection, who: &AuthUser, needs: Permission, p: &ListParams) -> AppResult<Vec<Property>> {
    who.require(Permission::ViewReports)?;
    who.require(needs)?;
    p.check_range()?;
    let mut q = properties::table.into_boxed();
    if let Some(ids) = scope(c, who)?.ids() {
        q = q.filter(properties::id.eq_any(ids));
    }
    if let Some(id) = p.property_id {
        q = q.filter(properties::id.eq(id));
    }
    Ok(q.order(properties::name).select(Property::as_select()).load(c)?)
}

fn ids(properties: &[Property]) -> Vec<Uuid> {
    properties.iter().map(|p| p.id).collect()
}

pub fn rate(occupied: i64, total: i64) -> Decimal {
    if total == 0 {
        return Decimal::ZERO;
    }
    schedule::money(Decimal::from(occupied * 100) / Decimal::from(total))
}

/// Occupancy is derived from lease dates, so it can be asked for any day via `to`.
pub fn occupancy(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<OccupancyReport> {
    let props = in_scope(c, who, Permission::ViewProperties, p)?;
    let day = p.to.unwrap_or_else(today);
    let units: Vec<(Uuid, Uuid, String)> = units::table
        .filter(units::property_id.eq_any(ids(&props)))
        .filter(units::status.ne("inactive"))
        .select((units::id, units::property_id, units::status))
        .load(c)?;
    let leases: Vec<(Uuid, NaiveDate, NaiveDate, Option<NaiveDate>)> = leases::table
        .filter(leases::property_id.eq_any(ids(&props)))
        .filter(leases::status.eq_any(OCCUPYING))
        .select((leases::unit_id, leases::start_date, leases::end_date, leases::terminated_on))
        .load(c)?;
    let covered: HashSet<Uuid> =
        leases.iter().filter(|l| l.1 <= day && l.3.unwrap_or(l.2) >= day).map(|l| l.0).collect();
    let future: HashSet<Uuid> = leases.iter().filter(|l| l.1 > day).map(|l| l.0).collect();

    let row = |id: Uuid, name: String| OccupancyRow {
        property_id: id,
        property_name: name,
        total_units: 0,
        occupied: 0,
        reserved: 0,
        maintenance: 0,
        available: 0,
        occupancy_rate: Decimal::ZERO,
    };
    let mut totals = row(Uuid::nil(), "All properties".into());
    let mut rows = Vec::new();
    for property in props {
        let mut r = row(property.id, property.name);
        for (unit, _, status) in units.iter().filter(|u| u.1 == property.id) {
            r.total_units += 1;
            if covered.contains(unit) {
                r.occupied += 1;
            } else if status == "maintenance" {
                r.maintenance += 1;
            } else if future.contains(unit) {
                r.reserved += 1;
            } else {
                r.available += 1;
            }
        }
        r.occupancy_rate = rate(r.occupied, r.total_units);
        totals.total_units += r.total_units;
        totals.occupied += r.occupied;
        totals.reserved += r.reserved;
        totals.maintenance += r.maintenance;
        totals.available += r.available;
        rows.push(r);
    }
    totals.occupancy_rate = rate(totals.occupied, totals.total_units);
    Ok(OccupancyReport { as_of: day, totals, properties: rows })
}

fn currency_of(props: &[Property]) -> HashMap<Uuid, String> {
    props.iter().map(|p| (p.id, p.currency.clone())).collect()
}

fn in_range(d: NaiveDate, p: &ListParams) -> bool {
    p.from.is_none_or(|f| d >= f) && p.to.is_none_or(|t| d <= t)
}

fn collected(c: &mut PgConnection, props: &[Property], p: &ListParams) -> AppResult<Vec<(Uuid, Decimal, NaiveDate)>> {
    let rows: Vec<(Uuid, Decimal, NaiveDate)> = payments::table
        .filter(payments::property_id.eq_any(ids(props)))
        .filter(payments::status.eq("recorded"))
        .select((payments::property_id, payments::amount, payments::paid_on))
        .load(c)?;
    Ok(rows.into_iter().filter(|r| in_range(r.2, p)).collect())
}

fn live_invoices(c: &mut PgConnection, props: &[Property]) -> AppResult<Vec<Invoice>> {
    Ok(invoices::table
        .filter(invoices::property_id.eq_any(ids(props)))
        .filter(invoices::status.ne("void"))
        .select(Invoice::as_select())
        .load(c)?)
}

/// `from`/`to` bound invoice due dates and payment dates; balances are as of today.
pub fn financial(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<FinancialSummary>> {
    let props = in_scope(c, who, Permission::ViewFinance, p)?;
    let currency = currency_of(&props);
    let mut out = BTreeMap::<String, FinancialSummary>::new();
    for code in currency.values() {
        out.entry(code.clone()).or_insert_with(|| FinancialSummary {
            currency: code.clone(),
            invoiced: Decimal::ZERO,
            collected: Decimal::ZERO,
            outstanding: Decimal::ZERO,
            overdue: Decimal::ZERO,
            late_fees_invoiced: Decimal::ZERO,
            deposits_held: Decimal::ZERO,
            deposits_refunded: Decimal::ZERO,
        });
    }
    let day = today();
    for i in live_invoices(c, &props)? {
        let Some(row) = out.get_mut(&currency[&i.property_id]) else { continue };
        if in_range(i.due_date, p) {
            row.invoiced += i.amount;
            if i.kind == "late_fee" {
                row.late_fees_invoiced += i.amount;
            }
        }
        if i.due_date <= day {
            row.outstanding += i.amount - i.amount_paid;
        }
        if i.due_date < day {
            row.overdue += i.amount - i.amount_paid;
        }
    }
    for (property, amount, _) in collected(c, &props, p)? {
        if let Some(row) = out.get_mut(&currency[&property]) {
            row.collected += amount;
        }
    }
    let deposits: Vec<DepositTransaction> = deposit_transactions::table
        .filter(deposit_transactions::property_id.eq_any(ids(&props)))
        .select(DepositTransaction::as_select())
        .load(c)?;
    for t in deposits {
        if let Some(row) = out.get_mut(&currency[&t.property_id]) {
            row.deposits_held += finance::held(std::slice::from_ref(&t));
            if t.kind == "refund" {
                row.deposits_refunded += t.amount;
            }
        }
    }
    Ok(out.into_values().collect())
}

pub fn rental_income(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<IncomeRow>> {
    let props = in_scope(c, who, Permission::ViewFinance, p)?;
    let currency = currency_of(&props);
    let mut months = BTreeMap::<(String, String), Decimal>::new();
    for (property, amount, day) in collected(c, &props, p)? {
        let month = format!("{:04}-{:02}", day.year(), day.month());
        *months.entry((currency[&property].clone(), month)).or_default() += amount;
    }
    Ok(months.into_iter().map(|((currency, month), collected)| IncomeRow { currency, month, collected }).collect())
}

pub fn outstanding(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<OutstandingRow>> {
    let props = in_scope(c, who, Permission::ViewFinance, p)?;
    let currency = currency_of(&props);
    let day = today();
    let names: HashMap<Uuid, String> =
        tenants::table.select((tenants::id, tenants::full_name)).load(c)?.into_iter().collect();
    let mut rows = BTreeMap::<Uuid, OutstandingRow>::new();
    for i in live_invoices(c, &props)? {
        let open = i.amount - i.amount_paid;
        if open <= Decimal::ZERO || i.due_date > day {
            continue;
        }
        let row = rows.entry(i.lease_id).or_insert_with(|| OutstandingRow {
            tenant_id: i.tenant_id,
            tenant_name: names.get(&i.tenant_id).cloned().unwrap_or_default(),
            lease_id: i.lease_id,
            currency: currency[&i.property_id].clone(),
            outstanding: Decimal::ZERO,
            overdue: Decimal::ZERO,
            oldest_due_date: i.due_date,
        });
        row.outstanding += open;
        if i.due_date < day {
            row.overdue += open;
        }
        row.oldest_due_date = row.oldest_due_date.min(i.due_date);
    }
    let mut rows: Vec<_> = rows.into_values().collect();
    rows.sort_by(|a, b| b.outstanding.cmp(&a.outstanding).then(a.lease_id.cmp(&b.lease_id)));
    Ok(rows)
}

/// Active leases ending between today and `to` (default: 90 days ahead).
pub fn expiring(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<ExpiringLease>> {
    let props = in_scope(c, who, Permission::ViewLeases, p)?;
    let day = today();
    let until = p.to.unwrap_or_else(|| day.checked_add_days(Days::new(90)).unwrap_or(day));
    let rows: Vec<Lease> = leases::table
        .filter(leases::property_id.eq_any(ids(&props)))
        .filter(leases::status.eq("active"))
        .filter(leases::end_date.between(day, until))
        .order((leases::end_date, leases::id))
        .select(Lease::as_select())
        .load(c)?;
    Ok(rows
        .into_iter()
        .map(|lease| ExpiringLease { days_remaining: (lease.end_date - day).num_days(), lease })
        .collect())
}

fn work_costs(c: &mut PgConnection, props: &[Property], p: &ListParams) -> AppResult<Vec<(WorkOrder, String)>> {
    let rows: Vec<(WorkOrder, String)> = work_orders::table
        .inner_join(maintenance_requests::table.on(maintenance_requests::id.eq(work_orders::request_id)))
        .filter(work_orders::property_id.eq_any(ids(props)))
        .filter(work_orders::status.ne("cancelled"))
        .select((WorkOrder::as_select(), maintenance_requests::category))
        .load(c)?;
    Ok(rows.into_iter().filter(|(w, _)| in_range(w.completed_at.unwrap_or(w.created_at).date_naive(), p)).collect())
}

pub fn maintenance_costs(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<MaintenanceCostRow>> {
    let props = in_scope(c, who, Permission::ViewMaintenance, p)?;
    let currency = currency_of(&props);
    let mut rows = BTreeMap::<(Uuid, String), MaintenanceCostRow>::new();
    for (order, category) in work_costs(c, &props, p)? {
        let row = rows.entry((order.property_id, category.clone())).or_insert_with(|| MaintenanceCostRow {
            property_id: order.property_id,
            currency: currency[&order.property_id].clone(),
            category,
            work_orders: 0,
            estimated: Decimal::ZERO,
            actual: Decimal::ZERO,
        });
        row.work_orders += 1;
        row.estimated += order.estimated_cost.unwrap_or_default();
        row.actual += order.actual_cost.unwrap_or_default();
    }
    Ok(rows.into_values().collect())
}

pub fn performance(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<Vec<PerformanceRow>> {
    let props = in_scope(c, who, Permission::ViewFinance, p)?;
    // `to` limits money rows here; occupancy is as of today.
    let current = ListParams { property_id: p.property_id, ..Default::default() };
    let occupancy = occupancy(c, who, &current)?;
    let income = collected(c, &props, p)?;
    let costs = work_costs(c, &props, p)?;
    let invoices = live_invoices(c, &props)?;
    let day = today();
    Ok(props
        .into_iter()
        .map(|property| {
            let collected: Decimal = income.iter().filter(|r| r.0 == property.id).map(|r| r.1).sum();
            let cost: Decimal =
                costs.iter().filter(|w| w.0.property_id == property.id).filter_map(|w| w.0.actual_cost).sum();
            PerformanceRow {
                occupancy_rate: occupancy
                    .properties
                    .iter()
                    .find(|o| o.property_id == property.id)
                    .map(|o| o.occupancy_rate)
                    .unwrap_or_default(),
                outstanding: invoices
                    .iter()
                    .filter(|i| i.property_id == property.id && i.due_date <= day)
                    .map(|i| i.amount - i.amount_paid)
                    .sum(),
                collected,
                maintenance_cost: cost,
                net: collected - cost,
                property_id: property.id,
                property_name: property.name,
                currency: property.currency,
            }
        })
        .collect())
}

fn counts(values: impl Iterator<Item = String>) -> Vec<Count> {
    let mut m = BTreeMap::<String, i64>::new();
    for v in values {
        *m.entry(v).or_default() += 1;
    }
    m.into_iter().map(|(key, count)| Count { key, count }).collect()
}

pub fn tenancy(c: &mut PgConnection, who: &AuthUser, p: &ListParams) -> AppResult<TenancyStats> {
    let props = in_scope(c, who, Permission::ViewTenants, p)?;
    let tenant_rows: Vec<(Uuid, String)> = tenant_properties::table
        .inner_join(tenants::table)
        .filter(tenant_properties::property_id.eq_any(ids(&props)))
        .select((tenants::id, tenants::verification_status))
        .distinct()
        .load(c)?;
    let leases: Vec<(String, NaiveDate, NaiveDate)> = leases::table
        .filter(leases::property_id.eq_any(ids(&props)))
        .select((leases::status, leases::start_date, leases::end_date))
        .load(c)?;
    let active: Vec<i64> = leases.iter().filter(|l| l.0 == "active").map(|l| (l.2 - l.1).num_days() + 1).collect();
    Ok(TenancyStats {
        tenants_total: tenant_rows.len() as i64,
        tenants_by_verification: counts(tenant_rows.into_iter().map(|t| t.1)),
        leases_by_status: counts(leases.into_iter().map(|l| l.0)),
        active_leases: active.len() as i64,
        average_term_days: active.iter().sum::<i64>() / (active.len() as i64).max(1),
    })
}
