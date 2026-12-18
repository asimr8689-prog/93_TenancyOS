use chrono::Utc;
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use super::{audit, scope};
use crate::auth::{AuthUser, Permission};
use crate::dto::{requests::*, responses::*};
use crate::errors::AppResult;
use crate::models::*;
use crate::repositories::operations;
use crate::schema::*;

fn services_of(c: &mut PgConnection, id: Uuid) -> AppResult<Vec<String>> {
    Ok(vendor_services::table
        .filter(vendor_services::vendor_id.eq(id))
        .order(vendor_services::category)
        .select(vendor_services::category)
        .load(c)?)
}

fn set_services(c: &mut PgConnection, id: Uuid, categories: &[Category]) -> AppResult<()> {
    diesel::delete(vendor_services::table.filter(vendor_services::vendor_id.eq(id))).execute(c)?;
    for category in categories {
        diesel::insert_into(vendor_services::table)
            .values((vendor_services::vendor_id.eq(id), vendor_services::category.eq(category.as_str())))
            .on_conflict_do_nothing()
            .execute(c)?;
    }
    Ok(())
}

pub fn get(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<VendorDetail> {
    who.require(Permission::ViewVendors)?;
    Ok(VendorDetail { vendor: operations::vendor(c, id)?, services: services_of(c, id)? })
}

/// Creates a vendor, or replaces it when `existing` is given.
pub fn save(c: &mut PgConnection, who: &AuthUser, existing: Option<Uuid>, r: VendorInput) -> AppResult<VendorDetail> {
    who.require(Permission::ManageVendors)?;
    c.transaction(|c| {
        let (id, created_at) = match existing {
            Some(id) => (id, operations::vendor(c, id)?.created_at),
            None => (Uuid::new_v4(), Utc::now()),
        };
        let row = Vendor {
            id,
            name: r.name.trim().into(),
            contact_name: r.contact_name,
            email: r.email,
            phone: r.phone,
            status: r.status.unwrap_or(ActiveStatus::Active).as_str().into(),
            created_at,
        };
        if existing.is_some() {
            diesel::update(vendors::table.find(id)).set(&row).execute(c)?;
        } else {
            diesel::insert_into(vendors::table).values(&row).execute(c)?;
        }
        set_services(c, id, &r.services)?;
        audit(
            c,
            Some(who.id),
            if existing.is_some() { "vendor.updated" } else { "vendor.created" },
            "vendor",
            id,
            None,
            json!({"name": row.name}),
        )?;
        get(c, who, id)
    })
}

/// Work and cost history, limited to the caller's properties.
pub fn history(c: &mut PgConnection, who: &AuthUser, id: Uuid) -> AppResult<VendorHistory> {
    who.require(Permission::ViewVendors)?;
    operations::vendor(c, id)?;
    let scope = scope(c, who)?;
    let mut orders = work_orders::table.filter(work_orders::vendor_id.eq(id)).into_boxed();
    let mut costs =
        vendor_costs::table.inner_join(properties::table).filter(vendor_costs::vendor_id.eq(id)).into_boxed();
    if let Some(ids) = scope.ids() {
        orders = orders.filter(work_orders::property_id.eq_any(ids.clone()));
        costs = costs.filter(vendor_costs::property_id.eq_any(ids));
    }
    let work_orders = orders.order(work_orders::created_at.desc()).select(WorkOrder::as_select()).load(c)?;
    let rows: Vec<(VendorCost, String)> = costs
        .order(vendor_costs::incurred_on.desc())
        .select((VendorCost::as_select(), properties::currency))
        .load(c)?;
    let mut totals = std::collections::BTreeMap::<String, Decimal>::new();
    for (cost, currency) in &rows {
        *totals.entry(currency.clone()).or_default() += cost.amount;
    }
    Ok(VendorHistory {
        work_orders,
        costs: rows.into_iter().map(|r| r.0).collect(),
        total_cost_by_currency: totals.into_iter().map(|(currency, amount)| Money { currency, amount }).collect(),
    })
}
