use chrono::Utc;
use diesel::prelude::*;
use uuid::Uuid;

use super::{order_by, paginate, Scope};
use crate::dto::common::{ListParams, Order, Page};
use crate::errors::{AppError, AppResult};
use crate::models::*;
use crate::schema::*;

pub fn invoice(c: &mut PgConnection, id: Uuid) -> AppResult<Invoice> {
    invoices::table.find(id).select(Invoice::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Invoice"))
}

pub fn lock_invoice(c: &mut PgConnection, id: Uuid) -> AppResult<Invoice> {
    invoices::table
        .find(id)
        .select(Invoice::as_select())
        .for_update()
        .first(c)
        .optional()?
        .ok_or(AppError::NotFound("Invoice"))
}

pub fn payment(c: &mut PgConnection, id: Uuid) -> AppResult<Payment> {
    payments::table.find(id).select(Payment::as_select()).first(c).optional()?.ok_or(AppError::NotFound("Payment"))
}

pub fn deposits_of(c: &mut PgConnection, lease: Uuid) -> AppResult<Vec<DepositTransaction>> {
    Ok(deposit_transactions::table
        .filter(deposit_transactions::lease_id.eq(lease))
        .order((deposit_transactions::created_at, deposit_transactions::id))
        .select(DepositTransaction::as_select())
        .load(c)?)
}

pub fn list_invoices(
    c: &mut PgConnection,
    scope: &Scope,
    tenant: Option<Uuid>,
    p: &ListParams,
) -> AppResult<Page<Invoice>> {
    p.check_range()?;
    let key = p.sort_key("due_date");
    if !["due_date", "amount", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let today = Utc::now().date_naive();
    let build = || {
        let mut q = invoices::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(invoices::property_id.eq_any(ids));
        }
        if let Some(t) = tenant {
            q = q.filter(invoices::tenant_id.eq(t));
        }
        if let Some(v) = p.tenant_id {
            q = q.filter(invoices::tenant_id.eq(v));
        }
        if let Some(v) = p.property_id {
            q = q.filter(invoices::property_id.eq(v));
        }
        if let Some(v) = p.lease_id {
            q = q.filter(invoices::lease_id.eq(v));
        }
        match p.status.as_deref() {
            Some("overdue") => {
                q = q.filter(invoices::status.eq_any(["open", "partially_paid"])).filter(invoices::due_date.lt(today));
            }
            Some(s) => q = q.filter(invoices::status.eq(s.to_string())),
            None => {}
        }
        if let Some(v) = p.from {
            q = q.filter(invoices::due_date.ge(v));
        }
        if let Some(v) = p.to {
            q = q.filter(invoices::due_date.le(v));
        }
        if let Some(l) = p.like() {
            q = q.filter(invoices::invoice_number.ilike(l));
        }
        q
    };
    let d = p.desc(Order::Asc);
    paginate!(c, p, build, |q: invoices::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Invoice::as_select());
        match key {
            "amount" => order_by!(q, invoices::amount, d, invoices::id),
            "created_at" => order_by!(q, invoices::created_at, d, invoices::id),
            _ => order_by!(q, invoices::due_date, d, invoices::id),
        }
    })
}

pub fn list_payments(
    c: &mut PgConnection,
    scope: &Scope,
    tenant: Option<Uuid>,
    p: &ListParams,
) -> AppResult<Page<Payment>> {
    p.check_range()?;
    let key = p.sort_key("paid_on");
    if !["paid_on", "amount", "created_at"].contains(&key) {
        return Err(p.bad_sort());
    }
    let build = || {
        let mut q = payments::table.into_boxed::<diesel::pg::Pg>();
        if let Some(ids) = scope.ids() {
            q = q.filter(payments::property_id.eq_any(ids));
        }
        if let Some(t) = tenant {
            q = q.filter(payments::tenant_id.eq(t));
        }
        if let Some(v) = p.tenant_id {
            q = q.filter(payments::tenant_id.eq(v));
        }
        if let Some(v) = p.property_id {
            q = q.filter(payments::property_id.eq(v));
        }
        if let Some(v) = p.lease_id {
            q = q.filter(payments::lease_id.eq(v));
        }
        if let Some(s) = &p.status {
            q = q.filter(payments::status.eq(s.clone()));
        }
        if let Some(v) = p.from {
            q = q.filter(payments::paid_on.ge(v));
        }
        if let Some(v) = p.to {
            q = q.filter(payments::paid_on.le(v));
        }
        if let Some(l) = p.like() {
            q = q.filter(payments::receipt_number.ilike(l.clone()).or(payments::reference.assume_not_null().ilike(l)));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: payments::BoxedQuery<'static, diesel::pg::Pg>| {
        let q = q.select(Payment::as_select());
        match key {
            "amount" => order_by!(q, payments::amount, d, payments::id),
            "created_at" => order_by!(q, payments::created_at, d, payments::id),
            _ => order_by!(q, payments::paid_on, d, payments::id),
        }
    })
}

/// Deposit refunds across the caller's properties.
pub fn list_refunds(c: &mut PgConnection, scope: &Scope, p: &ListParams) -> AppResult<Page<DepositTransaction>> {
    let build = || {
        let mut q =
            deposit_transactions::table.into_boxed::<diesel::pg::Pg>().filter(deposit_transactions::kind.eq("refund"));
        if let Some(ids) = scope.ids() {
            q = q.filter(deposit_transactions::property_id.eq_any(ids));
        }
        if let Some(v) = p.property_id {
            q = q.filter(deposit_transactions::property_id.eq(v));
        }
        if let Some(v) = p.lease_id {
            q = q.filter(deposit_transactions::lease_id.eq(v));
        }
        q
    };
    let d = p.desc(Order::Desc);
    paginate!(c, p, build, |q: deposit_transactions::BoxedQuery<'static, diesel::pg::Pg>| {
        order_by!(
            q.select(DepositTransaction::as_select()),
            deposit_transactions::created_at,
            d,
            deposit_transactions::id
        )
    })
}
