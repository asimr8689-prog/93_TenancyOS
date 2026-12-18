mod common;
use common::*;
use serde_json::{json, Value};

#[actix_web::test]
async fn maintenance_workflow_with_vendor_cost() {
    let w = world().await;
    w.active(&w.unit_a1, &w.tenant_a, months(-1), months(11)).await;
    let vendor = w
        .ctx
        .ok(&w.coordinator, "/vendors", json!({"name": "Pipes Ltd", "phone": "0211111111", "services": ["plumbing"]}))
        .await;
    let request = w.ctx.ok(&w.tenant, "/maintenance",
        json!({"unit_id": w.unit_a1, "category": "plumbing", "priority": "high", "title": "Leak", "description": "Leak"})).await;
    let base = format!("/maintenance/{}", id(&request));
    assert_eq!(w.ctx.fetch(&w.coordinator, "/technicians").await.as_array().unwrap().len(), 2);
    assert_eq!(w.ctx.get(&w.tenant, "/technicians").await.0, 403);
    w.ctx
        .ok(
            &w.coordinator,
            &format!("{base}/triage"),
            json!({"category": "plumbing", "priority": "emergency", "version": 1}),
        )
        .await;
    // Only technicians can be assigned, and tenants cannot assign at all.
    let bad = json!({"technician_id": w.manager_id});
    assert_eq!(w.ctx.post(&w.coordinator, &format!("{base}/work-orders"), bad).await.0, 422);
    assert_eq!(w.ctx.post(&w.tenant, &format!("{base}/work-orders"), json!({"technician_id": w.tech_id})).await.0, 403);
    let order = w
        .ctx
        .ok(
            &w.coordinator,
            &format!("{base}/work-orders"),
            json!({"technician_id": w.tech_id, "vendor_id": vendor["id"], "estimated_cost": "200.00"}),
        )
        .await;
    assert_eq!(
        w.ctx.post(&w.coordinator, &format!("{base}/work-orders"), json!({"technician_id": w.tech_id})).await.0,
        409
    );

    let status = format!("/work-orders/{}/status", id(&order));
    // Other technicians cannot see or move the job.
    assert_eq!(w.ctx.get(&w.tech2, &base).await.0, 404);
    assert_eq!(w.ctx.post(&w.tech2, &status, json!({"action": "start"})).await.0, 404);
    assert_eq!(w.ctx.fetch(&w.tech2, "/work-orders").await["total"], 0);
    assert_eq!(w.ctx.fetch(&w.tech, "/work-orders").await["total"], 1);
    assert_eq!(w.ctx.post(&w.tech, &status, json!({"action": "complete", "actual_cost": "1"})).await.0, 409);
    w.ctx.ok(&w.tech, &status, json!({"action": "start"})).await;
    assert_eq!(w.ctx.post(&w.tech, &status, json!({"action": "complete"})).await.0, 422);
    assert_eq!(w.ctx.post(&w.tech, &status, json!({"action": "cancel"})).await.0, 403);
    assert_eq!(w.ctx.post(&w.tenant, &format!("{base}/confirm"), json!({"satisfied": true})).await.0, 409);
    w.ctx.ok(&w.tech, &status, json!({"action": "complete", "actual_cost": "250.00"})).await;
    let confirmed = w.ctx.ok(&w.tenant, &format!("{base}/confirm"), json!({"satisfied": true, "note": "Fixed"})).await;
    assert_eq!(confirmed["status"], "confirmed");

    assert_eq!(w.ctx.fetch(&w.tech, &base).await["location"]["unit_number"], "101");
    let tenant_view = w.ctx.fetch(&w.tenant, &base).await;
    assert!(tenant_view["work_orders"].as_array().unwrap().is_empty(), "costs are internal");
    assert!(tenant_view["updates"].as_array().unwrap().len() >= 5);
    let history = w.ctx.fetch(&w.manager, &format!("/vendors/{}/history", id(&vendor))).await;
    assert_eq!(num(&history["total_cost_by_currency"][0]["amount"]), 250.0);
    let other = w.ctx.fetch(&w.manager2, &format!("/vendors/{}/history", id(&vendor))).await;
    assert!(other["costs"].as_array().unwrap().is_empty() && other["work_orders"].as_array().unwrap().is_empty());
    let costs = w.ctx.fetch(&w.owner, "/reports/maintenance-costs").await;
    assert_eq!((num(&costs[0]["estimated"]), num(&costs[0]["actual"])), (200.0, 250.0));
    let notes = w.ctx.fetch(&w.tenant, "/notifications?status=unread").await;
    assert!(notes["data"].as_array().unwrap().iter().any(|n| n["kind"] == "maintenance_status"));
}

#[actix_web::test]
async fn inspections_damage_and_deposit_deduction() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-6), months(6)).await;
    w.ctx
        .ok(
            &w.finance,
            &format!("/leases/{}/deposit", id(&lease)),
            json!({"kind": "received", "amount": "2000", "reason": "Deposit"}),
        )
        .await;
    let created = w.ctx.ok(&w.manager, "/inspections",
        json!({"unit_id": w.unit_a1, "lease_id": lease["id"], "inspection_type": "move_out", "scheduled_date": today()})).await;
    let base = format!("/inspections/{}", id(&created));
    let done = json!({"overall_condition": "fair"});
    assert_eq!(w.ctx.post(&w.manager, &format!("{base}/complete"), done.clone()).await.0, 422);
    let items: Vec<Value> = created["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| json!({"area": i["area"], "item": i["item"], "condition": "good"}))
        .collect();
    let (s, v) = w.ctx.put(&w.manager, &format!("{base}/items"), json!({"items": items})).await;
    assert_eq!(s, 200, "{v}");
    w.ctx.ok(&w.manager, &format!("{base}/complete"), done.clone()).await;
    assert_eq!(w.ctx.post(&w.manager, &format!("{base}/complete"), done).await.0, 409);
    let damage = w
        .ctx
        .ok(
            &w.manager,
            &format!("{base}/damages"),
            json!({"description": "Broken door", "severity": "major", "estimated_cost": "500"}),
        )
        .await;
    let charge = format!("/damages/{}/charge", id(&damage));
    assert_eq!(w.ctx.post(&w.manager, &charge, json!({"amount": "450"})).await.0, 403);
    w.ctx.ok(&w.finance, &charge, json!({"amount": "450"})).await;
    assert_eq!(w.ctx.post(&w.finance, &charge, json!({"amount": "450"})).await.0, 409);
    let ledger = w.ctx.fetch(&w.finance, &format!("/leases/{}/deposit", id(&lease))).await;
    assert_eq!(num(&ledger["held"]), 1550.0);
    assert_eq!(w.ctx.get(&w.tenant, &base).await.0, 200);
    assert_eq!(w.ctx.get(&w.tenant2, &base).await.0, 404);
}

#[actix_web::test]
async fn occupancy_and_financial_reports() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-1), months(2)).await;
    let first = w.invoices(&lease).await[0].clone();
    let (s, v) = w
        .ctx
        .pay(&w.finance, "report-key-001", json!({"invoice_id": first["id"], "amount": "1000.00", "method": "cash"}))
        .await;
    assert_eq!(s, 201, "{v}");

    let occupancy = w.ctx.fetch(&w.manager, "/reports/occupancy").await;
    assert_eq!(
        (occupancy["totals"]["total_units"].as_i64(), occupancy["totals"]["occupied"].as_i64()),
        (Some(2), Some(1))
    );
    assert_eq!(num(&occupancy["totals"]["occupancy_rate"]), 50.0);
    assert_eq!(w.ctx.fetch(&w.admin, "/reports/occupancy").await["totals"]["total_units"], 3);
    // Scoped caller asking for a foreign property gets nothing.
    let foreign = w.ctx.fetch(&w.manager, &format!("/reports/occupancy?property_id={}", w.property_b)).await;
    assert_eq!(foreign["totals"]["total_units"], 0);

    let money = w.ctx.fetch(&w.finance, "/reports/financial").await;
    assert_eq!(money[0]["currency"], "PKR");
    assert_eq!(num(&money[0]["collected"]), 1000.0);
    assert_eq!(num(&money[0]["outstanding"]), 1000.0);
    assert_eq!(num(&w.ctx.fetch(&w.owner, "/reports/rental-income").await[0]["collected"]), 1000.0);
    assert_eq!(num(&w.ctx.fetch(&w.finance, "/reports/outstanding").await[0]["outstanding"]), 1000.0);
    let performance = w.ctx.fetch(&w.owner, "/reports/property-performance").await;
    assert_eq!(performance.as_array().unwrap().len(), 1);
    assert_eq!(num(&performance[0]["net"]), 1000.0);
    assert_eq!(w.ctx.fetch(&w.manager, "/reports/lease-expirations").await.as_array().unwrap().len(), 1);
    let stats = w.ctx.fetch(&w.manager, "/reports/tenancy").await;
    assert_eq!((stats["tenants_total"].as_i64(), stats["active_leases"].as_i64()), (Some(2), Some(1)));
    assert_eq!(w.ctx.get(&w.coordinator, "/reports/financial").await.0, 403);
    assert_eq!(w.ctx.get(&w.finance, "/reports/financial?from=2030-01-01&to=2020-01-01").await.0, 400);
}

#[actix_web::test]
async fn openapi_documents_every_route() {
    let api = serde_json::to_value(tenancyos::app::openapi()).unwrap();
    let paths = api["paths"].as_object().unwrap();
    let operations: usize = paths.values().map(|p| p.as_object().unwrap().len()).sum();
    assert_eq!(operations, 97);
    assert!(paths.keys().all(|k| k.starts_with("/api/v1/")));
    assert!(api["components"]["schemas"]["Lease"].is_object());
}
