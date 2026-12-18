use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use super::{audit, ensure_property, leases as lease_service, notifications, number, schedule, scope, tenants, today};
use crate::auth::{AuthUser, Permission, Role};
use crate::dto::{requests::*, responses::*};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::repositories::{finance, leasing};
use crate::schema::*;

fn status_for(amount: Decimal, paid: Decimal) -> &'static str {
    if paid.is_zero() {
        "open"
    } else if paid < amount {
        "partially_paid"
    } else {
        "paid"
    }
}

#[allow(clippy::too_many_arguments)]
fn new_invoice(
    lease: &Lease,
    kind: &str,
    description: String,
    amount: Decimal,
    due_date: NaiveDate,
    period: Option<(NaiveDate, NaiveDate)>,
    parent: Option<Uuid>,
) -> Invoice {
    Invoice {
        id: Uuid::new_v4(),
        invoice_number: number("INV"),
        lease_id: lease.id,
        property_id: lease.property_id,
        tenant_id: lease.tenant_id,
        kind: kind.into(),
        parent_invoice_id: parent,
        description,
        period_start: period.map(|p| p.0),
        period_end: period.map(|p| p.1),
        due_date,
        amount: schedule::money(amount),
        amount_paid: Decimal::ZERO,
        status: "open".into(),
        created_at: Utc::now(),
    }
}

/// One invoice per billing period, due on the first day of the period.
pub fn generate_rent_invoices(c: &mut PgConnection, lease: &Lease) -> AppResult<()> {
    let rows: Vec<Invoice> =
        schedule::periods(lease.start_date, lease.end_date, lease.rent_amount, &lease.payment_frequency)
            .into_iter()
            .map(|p| {
                let text = format!("Rent {} to {}", p.start, p.end);
                new_invoice(lease, "rent", text, p.amount, p.start, Some((p.start, p.end)), None)
            })
            .filter(|i| i.amount > Decimal::ZERO)
            .collect();
    diesel::insert_into(invoices::table).values(&rows).execute(c)?;
    Ok(())
}

fn lease_invoices_for_update(c: &mut PgConnection, lease: Uuid) -> AppResult<Vec<Invoice>> {
    Ok(invoices::table
        .filter(invoices::lease_id.eq(lease))
        .filter(invoices::status.ne("void"))
        .order(invoices::id)
        .select(Invoice::as_select())
        .for_update()
        .load(c)?)
}

fn void(c: &mut PgConnection, id: Uuid) -> AppResult<()> {
    diesel::update(invoices::table.find(id)).set(invoices::status.eq("void")).execute(c)?;
    Ok(())
}

pub fn void_all(c: &mut PgConnection, lease: Uuid) -> AppResult<()> {
    for invoice in lease_invoices_for_update(c, lease)? {
        if !invoice.amount_paid.is_zero() {
            return Err(AppError::Conflict("Reverse the recorded payments before cancelling this lease".into()));
        }
        void(c, invoice.id)?;
    }
    Ok(())
}

/// On termination: voids rent for periods after `end` and prorates the period containing it.
pub fn truncate_schedule(c: &mut PgConnection, lease: Uuid, end: NaiveDate) -> AppResult<()> {
    for mut invoice in lease_invoices_for_update(c, lease)? {
        let (Some(from), Some(to)) = (invoice.period_start, invoice.period_end) else { continue };
        if from > end {
            if !invoice.amount_paid.is_zero() {
                return Err(AppError::Conflict("Reverse payments for periods after the termination date first".into()));
            }
            void(c, invoice.id)?;
            diesel::update(
                invoices::table.filter(invoices::parent_invoice_id.eq(invoice.id)).filter(invoices::status.eq("open")),
            )
            .set(invoices::status.eq("void"))
            .execute(c)?;
        } else if to > end {
            let prorated = schedule::prorate(invoice.amount, from, to, end);
            if invoice.amount_paid > prorated {
                return Err(AppError::Conflict(
                    "The final period is paid beyond the prorated amount; reverse that payment first".into(),
                ));
            }
            invoice.amount = prorated;
            invoice.period_end = Some(end);
            invoice.description = format!("Rent {from} to {end} (prorated on termination)");
            invoice.status = status_for(prorated, invoice.amount_paid).into();
            diesel::update(invoices::table.find(invoice.id)).set(&invoice).execute(c)?;
        }
    }
    Ok(())
}

/// Whose financial rows the caller may list.
pub fn view_filter(c: &mut PgConnection, who: &AuthUser) -> AppResult<(crate::repositories::Scope, Option<Uuid>)> {
    who.require(Permission::ViewFinance)?;
    if who.role == Role::Tenant {
        let own = leasing::tenant_by_user(c, who.id)?.map(|t| t.id).unwrap_or_else(Uuid::nil);
        return Ok((crate::repositories::Scope::All, Some(own)));
    }
    Ok((scope(c, who)?, None))
}

fn ensure_row(c: &mut PgConnection, who: &AuthUser, property: Uuid, tenant: Uuid, what: &'static str) -> AppResult<()> {
    let (scope, own) = view_filter(c, who)?;
    if scope.contains(property) && own.is_none_or(|t| t == tenant) {
        Ok(())
    } else {
        Err(AppError::NotFound(what))
    }
}

pub fn get_invoice(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<Invoice> {
    let invoice = finance::invoice(c, id)?;
    ensure_row(c, who, invoice.property_id, invoice.tenant_id, "Invoice")?;
    Ok(invoice)
}

pub fn create_charge(c: &mut PgConnection, who: &AuthUser, r: CreateCharge) -> AppResult<Invoice> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let lease = leasing::lock_lease(c, r.lease_id)?;
        ensure_property(c, who, lease.property_id, "Lease")?;
        if matches!(lease.status.as_str(), "draft" | "cancelled") {
            return Err(AppError::Conflict("Charges need a lease that has been activated".into()));
        }
        let invoice = new_invoice(&lease, r.kind.as_str(), r.description, r.amount, r.due_date, None, None);
        diesel::insert_into(invoices::table).values(&invoice).execute(c)?;
        audit(
            c,
            Some(who.id),
            "invoice.created",
            "invoice",
            invoice.id,
            Some(invoice.property_id),
            json!({"amount": invoice.amount, "kind": invoice.kind}),
        )?;
        Ok(invoice)
    })
}

pub fn void_invoice(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: Reason) -> AppResult<Invoice> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let mut invoice = finance::lock_invoice(c, id)?;
        ensure_property(c, who, invoice.property_id, "Invoice")?;
        if invoice.status != "open" {
            return Err(AppError::Conflict(format!("A {} invoice cannot be voided", invoice.status)));
        }
        void(c, id)?;
        invoice.status = "void".into();
        audit(
            c,
            Some(who.id),
            "invoice.voided",
            "invoice",
            id,
            Some(invoice.property_id),
            json!({"reason": r.reason}),
        )?;
        Ok(invoice)
    })
}

/// Adds one late fee to each rent invoice past its grace period. Safe to repeat.
pub fn apply_late_fees(c: &mut PgConnection, who: &AuthUser) -> AppResult<LateFeeResult> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let day = today();
        let scope = scope(c, who)?;
        let mut q = invoices::table
            .filter(invoices::kind.eq("rent"))
            .filter(invoices::status.eq_any(["open", "partially_paid"]))
            .filter(invoices::due_date.lt(day))
            .into_boxed();
        if let Some(ids) = scope.ids() {
            q = q.filter(invoices::property_id.eq_any(ids));
        }
        let overdue: Vec<Uuid> = q.order(invoices::id).select(invoices::id).load(c)?;
        let mut created = Vec::new();
        for id in overdue {
            // Row locks make concurrent runs and payments queue up behind each other.
            let invoice = finance::lock_invoice(c, id)?;
            if !matches!(invoice.status.as_str(), "open" | "partially_paid") {
                continue;
            }
            let existing: i64 = invoices::table
                .filter(invoices::parent_invoice_id.eq(invoice.id))
                .filter(invoices::kind.eq("late_fee"))
                .count()
                .get_result(c)?;
            if existing > 0 {
                continue;
            }
            let lease = leasing::lease(c, invoice.lease_id)?;
            if day.signed_duration_since(invoice.due_date).num_days() <= i64::from(lease.grace_days) {
                continue;
            }
            let fee =
                schedule::late_fee(&lease.late_fee_type, lease.late_fee_value, invoice.amount - invoice.amount_paid);
            if fee <= Decimal::ZERO {
                continue;
            }
            let text = format!("Late fee for {}", invoice.invoice_number);
            let row = new_invoice(&lease, "late_fee", text, fee, day, None, Some(invoice.id));
            diesel::insert_into(invoices::table).values(&row).execute(c)?;
            audit(
                c,
                Some(who.id),
                "invoice.late_fee",
                "invoice",
                row.id,
                Some(row.property_id),
                json!({"amount": row.amount, "for": invoice.invoice_number}),
            )?;
            notifications::to_tenant(
                c,
                row.tenant_id,
                "late_fee",
                "Late fee applied",
                &format!("A late fee of {} was added for invoice {}.", row.amount, invoice.invoice_number),
                "invoice",
                row.id,
            )?;
            created.push(row);
        }
        Ok(LateFeeResult { created })
    })
}

struct NewPayment {
    invoice_id: Uuid,
    amount: Decimal,
    method: PaymentMethod,
    reference: Option<String>,
    paid_on: NaiveDate,
}

/// Shared by manual and simulated payments. Returns `(payment, replayed)`.
/// The invoice row lock serialises concurrent payments against the same balance.
fn apply_payment(c: &mut PgConnection, actor: Uuid, key: &str, p: NewPayment) -> AppResult<(Payment, bool)> {
    let mut invoice = finance::lock_invoice(c, p.invoice_id)?;
    let earlier: Option<Payment> = payments::table
        .filter(payments::recorded_by.eq(actor))
        .filter(payments::idempotency_key.eq(key))
        .select(Payment::as_select())
        .first(c)
        .optional()?;
    if let Some(earlier) = earlier {
        let same = earlier.invoice_id == p.invoice_id
            && earlier.amount == p.amount
            && earlier.method == p.method.as_str()
            && (p.method == PaymentMethod::CardSimulated || earlier.reference == p.reference);
        return if same {
            Ok((earlier, true))
        } else {
            Err(AppError::Conflict("Idempotency-Key was already used for a different payment".into()))
        };
    }
    if !matches!(invoice.status.as_str(), "open" | "partially_paid") {
        return Err(AppError::Conflict(format!("Invoice is {}", invoice.status)));
    }
    let remaining = invoice.amount - invoice.amount_paid;
    if p.amount > remaining {
        return Err(AppError::Unprocessable(format!("Payment exceeds the outstanding balance of {remaining}")));
    }
    let payment = Payment {
        id: Uuid::new_v4(),
        receipt_number: number("RCT"),
        invoice_id: invoice.id,
        lease_id: invoice.lease_id,
        property_id: invoice.property_id,
        tenant_id: invoice.tenant_id,
        amount: p.amount,
        method: p.method.as_str().into(),
        reference: p.reference,
        idempotency_key: key.into(),
        status: "recorded".into(),
        paid_on: p.paid_on,
        recorded_by: actor,
        reversed_at: None,
        reversal_reason: None,
        created_at: Utc::now(),
    };
    diesel::insert_into(payments::table).values(&payment).execute(c)?;
    invoice.amount_paid += p.amount;
    invoice.status = status_for(invoice.amount, invoice.amount_paid).into();
    diesel::update(invoices::table.find(invoice.id)).set(&invoice).execute(c)?;
    audit(
        c,
        Some(actor),
        "payment.recorded",
        "payment",
        payment.id,
        Some(payment.property_id),
        json!({"amount": payment.amount, "invoice": invoice.invoice_number, "method": payment.method}),
    )?;
    notifications::to_tenant(
        c,
        payment.tenant_id,
        "payment_received",
        "Payment recorded",
        &format!("{} was recorded against invoice {}.", payment.amount, invoice.invoice_number),
        "payment",
        payment.id,
    )?;
    Ok((payment, false))
}

pub fn record_payment(c: &mut PgConnection, who: &AuthUser, key: &str, r: RecordPayment) -> AppResult<(Payment, bool)> {
    who.require(Permission::ManageFinance)?;
    let paid_on = r.paid_on.unwrap_or_else(today);
    if paid_on > today() {
        return Err(AppError::Unprocessable("paid_on cannot be in the future".into()));
    }
    c.transaction(|c| {
        let invoice = finance::invoice(c, r.invoice_id)?;
        ensure_property(c, who, invoice.property_id, "Invoice")?;
        apply_payment(
            c,
            who.id,
            key,
            NewPayment {
                invoice_id: r.invoice_id,
                amount: r.amount,
                method: r.method,
                reference: r.reference,
                paid_on,
            },
        )
    })
}

/// Stand-in for a payment gateway: no money moves and no card data is accepted.
pub fn simulate_payment(
    c: &mut PgConnection,
    who: &AuthUser,
    key: &str,
    r: SimulatePayment,
) -> AppResult<(Payment, bool)> {
    who.require(Permission::PayOwnInvoices)?;
    c.transaction(|c| {
        get_invoice(c, who, r.invoice_id)?;
        if r.outcome == SimulatedOutcome::Decline {
            return Err(AppError::Unprocessable("Simulated payment was declined".into()));
        }
        apply_payment(
            c,
            who.id,
            key,
            NewPayment {
                invoice_id: r.invoice_id,
                amount: r.amount,
                method: PaymentMethod::CardSimulated,
                reference: Some(number("SIM")),
                paid_on: today(),
            },
        )
    })
}

pub fn reverse_payment(c: &mut PgConnection, who: &AuthUser, id: Uuid, r: Reason) -> AppResult<Payment> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let found = finance::payment(c, id)?;
        ensure_property(c, who, found.property_id, "Payment")?;
        // Lock order matches apply_payment: invoice first.
        let mut invoice = finance::lock_invoice(c, found.invoice_id)?;
        let mut payment = finance::payment(c, id)?;
        if payment.status != "recorded" {
            return Err(AppError::Conflict("Payment has already been reversed".into()));
        }
        payment.status = "reversed".into();
        payment.reversed_at = Some(Utc::now());
        payment.reversal_reason = Some(r.reason.clone());
        diesel::update(payments::table.find(id)).set(&payment).execute(c)?;
        invoice.amount_paid -= payment.amount;
        invoice.status = status_for(invoice.amount, invoice.amount_paid).into();
        diesel::update(invoices::table.find(invoice.id)).set(&invoice).execute(c)?;
        audit(
            c,
            Some(who.id),
            "payment.reversed",
            "payment",
            id,
            Some(payment.property_id),
            json!({"amount": payment.amount, "reason": r.reason}),
        )?;
        Ok(payment)
    })
}

/// Aggregates invoices into due, overdue and upcoming amounts.
pub fn balance_of(rows: &[(Decimal, Decimal, NaiveDate)], currency: String, as_of: NaiveDate) -> Balance {
    let mut b = Balance {
        currency,
        due_now: Decimal::ZERO,
        overdue: Decimal::ZERO,
        upcoming: Decimal::ZERO,
        total_paid: Decimal::ZERO,
        as_of,
    };
    for (amount, paid, due) in rows {
        let open = *amount - *paid;
        b.total_paid += *paid;
        if *due > as_of {
            b.upcoming += open;
        } else {
            b.due_now += open;
            if *due < as_of {
                b.overdue += open;
            }
        }
    }
    b
}

fn balances(c: &mut PgConnection, lease_ids: Vec<Uuid>) -> AppResult<Vec<Balance>> {
    let rows: Vec<(String, Decimal, Decimal, NaiveDate)> = invoices::table
        .inner_join(properties::table)
        .filter(invoices::lease_id.eq_any(lease_ids))
        .filter(invoices::status.ne("void"))
        .select((properties::currency, invoices::amount, invoices::amount_paid, invoices::due_date))
        .load(c)?;
    let mut by_currency = std::collections::BTreeMap::<String, Vec<(Decimal, Decimal, NaiveDate)>>::new();
    for (currency, amount, paid, due) in rows {
        by_currency.entry(currency).or_default().push((amount, paid, due));
    }
    Ok(by_currency.into_iter().map(|(currency, rows)| balance_of(&rows, currency, today())).collect())
}

pub fn lease_balance(c: &mut PgConnection, who: &AuthUser, lease: Uuid) -> AppResult<Vec<Balance>> {
    who.require(Permission::ViewFinance)?;
    lease_service::visible(c, who, lease)?;
    balances(c, vec![lease])
}

/// Only the caller's properties contribute to the figures.
pub fn tenant_balance(c: &mut PgConnection, who: &AuthUser, tenant: Uuid) -> AppResult<Vec<Balance>> {
    who.require(Permission::ViewFinance)?;
    let (_, scope) = tenants::visible(c, who, tenant)?;
    let mut q = leases::table.filter(leases::tenant_id.eq(tenant)).select(leases::id).into_boxed();
    if let Some(ids) = scope.ids() {
        q = q.filter(leases::property_id.eq_any(ids));
    }
    let ids = q.load(c)?;
    balances(c, ids)
}

pub fn held(rows: &[DepositTransaction]) -> Decimal {
    rows.iter()
        .map(|t| match t.kind.as_str() {
            "received" | "transfer_in" => t.amount,
            _ => -t.amount,
        })
        .sum()
}

pub fn deposit_ledger(c: &mut PgConnection, who: &AuthUser, lease: Uuid) -> AppResult<DepositLedger> {
    who.require(Permission::ViewFinance)?;
    let lease = lease_service::visible(c, who, lease)?;
    let transactions = finance::deposits_of(c, lease.id)?;
    Ok(DepositLedger { agreed: lease.security_deposit, held: held(&transactions), transactions })
}

#[allow(clippy::too_many_arguments)]
fn deposit_row(
    c: &mut PgConnection,
    lease: &Lease,
    kind: &str,
    amount: Decimal,
    reason: String,
    reference: Option<String>,
    damage: Option<Uuid>,
    actor: Uuid,
) -> AppResult<DepositTransaction> {
    let row = DepositTransaction {
        id: Uuid::new_v4(),
        lease_id: lease.id,
        property_id: lease.property_id,
        kind: kind.into(),
        amount,
        reason,
        reference,
        damage_report_id: damage,
        recorded_by: actor,
        created_at: Utc::now(),
    };
    diesel::insert_into(deposit_transactions::table).values(&row).execute(c)?;
    audit(
        c,
        Some(actor),
        &format!("deposit.{kind}"),
        "deposit_transaction",
        row.id,
        Some(row.property_id),
        json!({"amount": amount, "lease": lease.lease_number}),
    )?;
    Ok(row)
}

/// Moves the held deposit between a lease and its renewal.
pub fn transfer_deposit(c: &mut PgConnection, actor: Uuid, from: &Lease, to: &Lease) -> AppResult<()> {
    let amount = held(&finance::deposits_of(c, from.id)?);
    if amount > Decimal::ZERO {
        deposit_row(c, from, "transfer_out", amount, format!("Moved to {}", to.lease_number), None, None, actor)?;
        deposit_row(c, to, "transfer_in", amount, format!("Moved from {}", from.lease_number), None, None, actor)?;
    }
    Ok(())
}

pub fn add_deposit(
    c: &mut PgConnection,
    who: &AuthUser,
    lease_id: Uuid,
    r: CreateDepositTransaction,
) -> AppResult<DepositTransaction> {
    who.require(Permission::ManageFinance)?;
    c.transaction(|c| {
        let lease = leasing::lock_lease(c, lease_id)?;
        ensure_property(c, who, lease.property_id, "Lease")?;
        post_deposit(c, who.id, &lease, r.kind, r.amount, r.reason, r.reference, None)
    })
}

/// Caller must hold the lease row lock.
#[allow(clippy::too_many_arguments)]
pub fn post_deposit(
    c: &mut PgConnection,
    actor: Uuid,
    lease: &Lease,
    kind: DepositKind,
    amount: Decimal,
    reason: String,
    reference: Option<String>,
    damage: Option<Uuid>,
) -> AppResult<DepositTransaction> {
    let balance = held(&finance::deposits_of(c, lease.id)?);
    let status = lease.status.as_str();
    match kind {
        DepositKind::Received => {
            if !matches!(status, "draft" | "active") {
                return Err(AppError::Conflict(format!("Cannot receive a deposit on a {status} lease")));
            }
            if balance + amount > lease.security_deposit {
                return Err(AppError::Unprocessable(format!(
                    "Deposit would exceed the agreed {}",
                    lease.security_deposit
                )));
            }
        }
        DepositKind::Deduction | DepositKind::Refund => {
            if kind == DepositKind::Refund && matches!(status, "draft" | "active") {
                return Err(AppError::Conflict("Deposits are refunded after the lease ends".into()));
            }
            if amount > balance {
                return Err(AppError::Unprocessable(format!("Only {balance} of the deposit is held")));
            }
        }
    }
    deposit_row(c, lease, kind.as_str(), amount, reason, reference, damage, actor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoice_status_follows_amount_paid() {
        let d = |v: i64| Decimal::from(v);
        assert_eq!(status_for(d(10), d(0)), "open");
        assert_eq!(status_for(d(10), d(4)), "partially_paid");
        assert_eq!(status_for(d(10), d(10)), "paid");
    }

    #[test]
    fn balances_split_by_due_date() {
        let day: NaiveDate = "2026-03-10".parse().unwrap();
        let d = |v: i64| Decimal::from(v);
        let rows = [
            (d(100), d(40), "2026-03-01".parse().unwrap()),
            (d(100), d(0), day),
            (d(100), d(0), "2026-04-01".parse().unwrap()),
        ];
        let b = balance_of(&rows, "USD".into(), day);
        assert_eq!((b.overdue, b.due_now, b.upcoming, b.total_paid), (d(60), d(160), d(100), d(40)));
    }
}
