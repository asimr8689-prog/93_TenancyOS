//! Fictional demo data, created through the same services the API uses.
use chrono::{Days, Months};
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::auth::{AuthUser, Role};
use crate::config::Config;
use crate::errors::{AppError, AppResult};
use crate::services::{
    accounts, finance, inspections, leases, maintenance, notifications, properties, tenants, today, vendors,
};

/// Demo accounts as `(email, name, role)`.
pub const USERS: [(&str, &str, Role); 11] = [
    ("admin@tenancyos.example", "Platform Admin", Role::Admin),
    ("owner@tenancyos.example", "Olivia Owner", Role::Owner),
    ("owner2@tenancyos.example", "Omar Owner", Role::Owner),
    ("manager@tenancyos.example", "Maria Manager", Role::Manager),
    ("finance@tenancyos.example", "Farah Finance", Role::Finance),
    ("coordinator@tenancyos.example", "Cody Coordinator", Role::Coordinator),
    ("technician@tenancyos.example", "Tariq Technician", Role::Technician),
    ("auditor@tenancyos.example", "Amna Auditor", Role::Auditor),
    ("tenant1@tenancyos.example", "Ayesha Tenant", Role::Tenant),
    ("tenant2@tenancyos.example", "Bilal Tenant", Role::Tenant),
    ("tenant3@tenancyos.example", "Hina Tenant", Role::Tenant),
];

fn from<T: DeserializeOwned>(v: Value) -> AppResult<T> {
    serde_json::from_value(v).map_err(|e| AppError::Internal(format!("seed data: {e}")))
}

pub fn run(c: &mut PgConnection, config: &Config) -> AppResult<()> {
    if config.app_env == "production" {
        return Err(AppError::BadRequest("Refusing to seed a production database".into()));
    }
    let password = std::env::var("SEED_DEMO_PASSWORD")
        .ok()
        .filter(|p| p.len() >= 10)
        .ok_or_else(|| AppError::BadRequest("Set SEED_DEMO_PASSWORD (10+ characters) before seeding".into()))?;
    let existing: i64 = crate::schema::users::table.count().get_result(c)?;
    if existing > 0 {
        tracing::warn!("database already has users; seed skipped");
        return Ok(());
    }
    // All or nothing: a failed seed leaves an empty database.
    c.transaction(|c| seed(c, &password))?;
    tracing::info!("demo data created");
    Ok(())
}

fn seed(c: &mut PgConnection, password: &str) -> AppResult<()> {
    let mut people = Vec::new();
    for (email, name, role) in USERS {
        let user = accounts::create_user(c, email, password, name, None, role)?;
        people.push(AuthUser { id: user.id, role, session_id: uuid::Uuid::nil() });
    }
    let [admin, owner, owner2, manager, fin, coordinator, technician, auditor, ..] = people.as_slice() else {
        return Err(AppError::Internal("seed users".into()));
    };

    let day = today();
    let back = |m: u32| day.checked_sub_months(Months::new(m)).unwrap_or(day);
    let ahead = |m: u32| day.checked_add_months(Months::new(m)).unwrap_or(day);
    let ahead_days = |d: u64| day.checked_add_days(Days::new(d)).unwrap_or(day);

    let mut amenity_ids = Vec::new();
    for name in ["Parking", "Lift", "Backup power", "Gym", "CCTV"] {
        amenity_ids.push(properties::create_amenity(c, admin, from(json!({"name": name}))?)?.id);
    }

    let mut units = Vec::new();
    let mut property_ids = Vec::new();
    for (code, name, kind, city, unit_count) in [
        ("HVR", "Harbor View Residences", "residential", "Karachi", 6),
        ("GCT", "Garden Court", "residential", "Lahore", 4),
        ("CBP", "Central Business Plaza", "commercial", "Islamabad", 3),
    ] {
        let p = properties::create(
            c,
            admin,
            from(json!({
                "code": code, "name": name, "property_type": kind, "address_line": format!("{unit_count} Demo Street"),
                "city": city, "country": "Pakistan", "currency": "PKR", "description": "Fictional demo property"
            }))?,
        )?;
        properties::set_property_amenities(c, admin, p.id, from(json!({"amenity_ids": &amenity_ids[..3]}))?)?;
        let building = properties::add_building(c, admin, p.id, from(json!({"name": "Block A", "floors": 4}))?)?;
        for n in 1..=unit_count {
            let unit_type = if kind == "commercial" { "office" } else { "apartment" };
            let unit = properties::add_unit(
                c,
                admin,
                p.id,
                from(json!({
                    "building_id": building.id, "unit_number": format!("A-{n}01"), "unit_type": unit_type,
                    "bedrooms": if kind == "commercial" { 0 } else { 2 }, "bathrooms": 1,
                    "area_sqm": "85.50", "market_rent": format!("{}", 45000 + n * 2500)
                }))?,
            )?;
            properties::add_room(
                c,
                admin,
                unit.id,
                from(json!({"name": "Main room", "room_type": "living", "area_sqm": "24.00"}))?,
            )?;
            units.push(unit);
        }
        property_ids.push(p.id);
    }

    // Harbor View and Garden Court share a team; the second owner holds only the plaza.
    let assign = |c: &mut PgConnection, property, who: &AuthUser, rel: &str, pct: Option<&str>| -> AppResult<()> {
        properties::assign(
            c,
            admin,
            property,
            from(json!({
                "user_id": who.id, "relationship": rel, "ownership_percent": pct, "start_date": back(24)
            }))?,
        )?;
        Ok(())
    };
    for &p in &property_ids[..2] {
        assign(c, p, owner, "owner", Some("100"))?;
        assign(c, p, auditor, "auditor", None)?;
    }
    assign(c, property_ids[2], owner2, "owner", Some("100"))?;
    for &p in &property_ids {
        assign(c, p, manager, "manager", None)?;
        assign(c, p, fin, "finance", None)?;
        assign(c, p, coordinator, "maintenance", None)?;
    }

    // (tenant user index, unit index, months ago started, months until end)
    let mut active = Vec::new();
    for (i, (unit, started, remaining)) in [(0usize, 5u32, 7u32), (1, 11, 1), (6, 2, 10)].into_iter().enumerate() {
        let (email, name, _) = USERS[8 + i];
        let property = units[unit].property_id;
        let tenant = tenants::create(
            c,
            manager,
            from(json!({
                "property_id": property, "full_name": name, "email": email, "phone": format!("+92 300 000000{i}"),
                "emergency_name": "Demo Contact", "emergency_phone": "+92 300 1111111", "emergency_relation": "Sibling"
            }))?,
        )?;
        tenants::link_account(c, manager, tenant.id, from(json!({"email": email}))?)?;
        tenants::verify(
            c,
            manager,
            tenant.id,
            from(json!({"status": "verified", "note": "Documents checked (demo)"}))?,
        )?;
        let rent = units[unit].market_rent;
        let lease = leases::create(
            c,
            manager,
            from(json!({
                "unit_id": units[unit].id, "tenant_id": tenant.id,
                "start_date": back(started), "end_date": ahead(remaining).pred_opt(),
                "rent_amount": rent.to_string(), "payment_frequency": "monthly",
                "security_deposit": (rent * Decimal::from(2)).to_string(),
                "late_fee_type": "percent", "late_fee_value": "5", "grace_days": 5
            }))?,
        )?;
        let lease = leases::activate(c, manager, lease.id, from(json!({"version": lease.version}))?)?;
        finance::add_deposit(
            c,
            fin,
            lease.id,
            from(json!({
                "kind": "received", "amount": lease.security_deposit.to_string(), "reason": "Security deposit",
                "reference": format!("DEP-{i}")
            }))?,
        )?;
        leases::add_document(
            c,
            manager,
            lease.id,
            from(json!({
                "document_type": "agreement", "filename": format!("{}.pdf", lease.lease_number),
                "content_type": "application/pdf", "size_bytes": 182000, "storage_reference": "demo://not-stored"
            }))?,
        )?;

        // Settle past rent; the third tenant is left in arrears and the second part-paid.
        let invoices: Vec<(uuid::Uuid, Decimal, chrono::NaiveDate)> = crate::schema::invoices::table
            .filter(crate::schema::invoices::lease_id.eq(lease.id))
            .filter(crate::schema::invoices::due_date.le(day))
            .order(crate::schema::invoices::due_date)
            .select((crate::schema::invoices::id, crate::schema::invoices::amount, crate::schema::invoices::due_date))
            .load(c)?;
        let count = invoices.len();
        for (n, (id, amount, due)) in invoices.into_iter().enumerate() {
            let amount = match (i, count - n) {
                (2, 1 | 2) => continue,
                (1, 1) => amount / Decimal::from(2),
                _ => amount,
            };
            finance::record_payment(
                c,
                fin,
                &format!("seed-{i}-{n:04}"),
                from(json!({
                    "invoice_id": id, "amount": amount.round_dp(2).to_string(), "method": "bank_transfer",
                    "reference": format!("TRX-{i}-{n}"), "paid_on": due
                }))?,
            )?;
        }
        active.push((tenant, lease));
    }
    finance::apply_late_fees(c, fin)?;

    let mut vendor_ids = Vec::new();
    for (name, services) in
        [("FlowFix Plumbing (demo)", vec!["plumbing"]), ("BrightSpark Electric (demo)", vec!["electrical", "hvac"])]
    {
        vendor_ids.push(
            vendors::save(
                c,
                coordinator,
                None,
                from(json!({"name": name, "phone": "+92 21 0000000", "services": services}))?,
            )?
            .vendor
            .id,
        );
    }

    let tenant_actor = &people[8];
    let done = maintenance::create(
        c,
        tenant_actor,
        from(
            json!({"unit_id": units[0].id, "category": "plumbing", "priority": "high", "title": "Kitchen tap leaking", "description": "Water drips constantly under the sink."}),
        )?,
    )?;
    let order = maintenance::create_work_order(
        c,
        coordinator,
        done.id,
        from(
            json!({"technician_id": technician.id, "vendor_id": vendor_ids[0], "estimated_cost": "3500.00", "scheduled_for": day}),
        )?,
    )?;
    maintenance::progress(c, technician, order.id, from(json!({"action": "start"}))?)?;
    maintenance::progress(
        c,
        technician,
        order.id,
        from(json!({"action": "complete", "actual_cost": "4100.00", "note": "Replaced cartridge"}))?,
    )?;
    maintenance::confirm(c, tenant_actor, done.id, from(json!({"satisfied": true}))?)?;
    let open = maintenance::create(
        c,
        tenant_actor,
        from(
            json!({"unit_id": units[0].id, "category": "electrical", "priority": "medium", "title": "Bedroom socket not working", "description": "No power on one wall socket."}),
        )?,
    )?;
    maintenance::create_work_order(
        c,
        coordinator,
        open.id,
        from(json!({"technician_id": technician.id, "estimated_cost": "1500.00"}))?,
    )?;
    maintenance::create(
        c,
        &people[9],
        from(
            json!({"unit_id": units[1].id, "category": "appliance", "priority": "low", "title": "Oven door loose", "description": "Door does not close fully."}),
        )?,
    )?;

    let (_, lease) = &active[0];
    let inspection = inspections::create(
        c,
        manager,
        from(
            json!({"unit_id": lease.unit_id, "lease_id": lease.id, "inspection_type": "move_in", "scheduled_date": day}),
        )?,
    )?;
    let items: Vec<Value> =
        inspections::CHECKLIST.iter().map(|(a, i)| json!({"area": a, "item": i, "condition": "good"})).collect();
    inspections::record_items(c, manager, inspection.inspection.id, from(json!({"items": items}))?)?;
    inspections::complete(
        c,
        manager,
        inspection.inspection.id,
        from(json!({"overall_condition": "good", "notes": "Recorded at handover"}))?,
    )?;
    let (_, ending) = &active[1];
    inspections::create(
        c,
        manager,
        from(
            json!({"unit_id": ending.unit_id, "lease_id": ending.id, "inspection_type": "move_out", "scheduled_date": ahead_days(2)}),
        )?,
    )?;

    notifications::run_reminders(c)?;
    Ok(())
}
