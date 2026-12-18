mod common;
use actix_web::http::Method;
use common::*;
use serde_json::{json, Value};

fn total(v: &Value) -> i64 {
    v["total"].as_i64().unwrap_or_else(|| panic!("not a page: {v}"))
}

#[actix_web::test]
async fn staff_only_see_assigned_properties() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-2), months(10)).await;
    assert_eq!(total(&w.ctx.fetch(&w.manager, "/properties").await), 1);
    assert_eq!(total(&w.ctx.fetch(&w.admin, "/properties").await), 2);
    assert_eq!(total(&w.ctx.fetch(&w.manager2, "/leases").await), 0);
    assert_eq!(total(&w.ctx.fetch(&w.manager2, "/invoices").await), 0);
    assert_eq!(total(&w.ctx.fetch(&w.manager2, "/tenants").await), 0);
    // Foreign identifiers look like they do not exist.
    for path in [
        format!("/properties/{}", w.property_a),
        format!("/units/{}", w.unit_a1),
        format!("/leases/{}", id(&lease)),
        format!("/leases/{}/deposit", id(&lease)),
        format!("/tenants/{}", w.tenant_a),
    ] {
        assert_eq!(w.ctx.get(&w.manager2, &path).await.0, 404, "{path}");
    }
    // Filtering by a foreign property id must not widen the scope.
    let filtered = w.ctx.fetch(&w.manager2, &format!("/leases?property_id={}", w.property_a)).await;
    assert_eq!(total(&filtered), 0);
    let body = w.lease_body(&w.unit_a2, &w.tenant_a2, today(), months(6));
    assert_eq!(w.ctx.post(&w.manager2, "/leases", body).await.0, 404);
    // Nor may a manager pull another portfolio's tenant into their own unit.
    let body = w.lease_body(&w.unit_b1, &w.tenant_a, today(), months(6));
    assert_eq!(w.ctx.post(&w.manager2, "/leases", body).await.0, 404);
    assert_eq!(w.ctx.get(&w.finance, &format!("/properties/{}", w.property_b)).await.0, 404);
}

#[actix_web::test]
async fn tenants_only_see_their_own_records() {
    let w = world().await;
    let mine = w.active(&w.unit_a1, &w.tenant_a, months(-1), months(11)).await;
    let theirs = w.active(&w.unit_a2, &w.tenant_a2, months(-1), months(11)).await;
    let leases = w.ctx.fetch(&w.tenant, "/leases").await;
    assert_eq!(total(&leases), 1);
    assert_eq!(leases["data"][0]["id"], mine["id"]);
    let other_invoice = id(&w.invoices(&theirs).await[0]);
    for path in [
        format!("/leases/{}", id(&theirs)),
        format!("/leases/{}/history", id(&theirs)),
        format!("/leases/{}/balance", id(&theirs)),
        format!("/invoices/{other_invoice}"),
        format!("/tenants/{}", w.tenant_a2),
    ] {
        assert_eq!(w.ctx.get(&w.tenant, &path).await.0, 404, "{path}");
    }
    let sneaky = w.ctx.fetch(&w.tenant, &format!("/invoices?tenant_id={}", w.tenant_a2)).await;
    assert_eq!(total(&sneaky), 0);
    let (s, _) = w
        .ctx
        .send(
            Method::POST,
            "/payments/simulate",
            Some(&w.tenant),
            Some(json!({"invoice_id": other_invoice, "amount": "10.00", "outcome": "success"})),
            Some("tenant-key-1"),
        )
        .await;
    assert_eq!(s, 404);
    // Maintenance: only the rented unit.
    let report = |unit: &str| json!({"unit_id": unit, "category": "plumbing", "priority": "low", "title": "Drip", "description": "Drip"});
    assert_eq!(w.ctx.post(&w.tenant, "/maintenance", report(&w.unit_a2)).await.0, 404);
    let request = w.ctx.ok(&w.tenant, "/maintenance", report(&w.unit_a1)).await;
    assert_eq!(w.ctx.get(&w.tenant2, &format!("/maintenance/{}", id(&request))).await.0, 404);
    for path in
        ["/properties", "/tenants", "/vendors", "/reports/financial", "/audit-logs", "/users", "/refunds", "/units"]
    {
        assert_eq!(w.ctx.get(&w.tenant, path).await.0, 403, "{path}");
    }
}

#[actix_web::test]
async fn owners_and_auditors_are_read_only() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-1), months(11)).await;
    let invoice = id(&w.invoices(&lease).await[0]);
    for token in [&w.owner, &w.auditor] {
        assert_eq!(total(&w.ctx.fetch(token, "/leases").await), 1);
        assert_eq!(
            w.ctx.post(token, "/leases", w.lease_body(&w.unit_a2, &w.tenant_a2, today(), months(3))).await.0,
            403
        );
        let pay = json!({"invoice_id": invoice, "amount": "5.00", "method": "cash"});
        assert_eq!(w.ctx.pay(token, "readonly-key-1", pay).await.0, 403);
        let unit = json!({"market_rent": "1.00", "version": 1});
        assert_eq!(w.ctx.put(token, &format!("/units/{}", w.unit_a2), unit).await.0, 403);
        assert_eq!(w.ctx.post(token, "/jobs/run", json!({})).await.0, 403);
    }
    // Auditors read the audit trail for their properties; owners do not.
    assert!(total(&w.ctx.fetch(&w.auditor, "/audit-logs").await) > 0);
    assert_eq!(w.ctx.get(&w.owner, "/audit-logs").await.0, 403);
    // Separation of duties.
    let pay = json!({"invoice_id": invoice, "amount": "5.00", "method": "cash"});
    assert_eq!(w.ctx.pay(&w.manager, "manager-key-01", pay).await.0, 403);
    assert_eq!(
        w.ctx.post(&w.finance, "/leases", w.lease_body(&w.unit_a2, &w.tenant_a2, today(), months(3))).await.0,
        403
    );
}

#[actix_web::test]
async fn ending_an_assignment_revokes_access() {
    let w = world().await;
    let list = w.ctx.fetch(&w.admin, &format!("/properties/{}/assignments", w.property_a)).await;
    let row = list.as_array().unwrap().iter().find(|a| a["user_id"] == w.manager_id.to_string()).unwrap();
    assert_eq!(w.ctx.get(&w.manager, &format!("/properties/{}", w.property_a)).await.0, 200);
    let path = format!("/properties/{}/assignments/{}", w.property_a, id(row));
    assert_eq!(w.ctx.send(Method::DELETE, &path, Some(&w.admin), None, None).await.0, 200);
    assert_eq!(w.ctx.get(&w.manager, &format!("/properties/{}", w.property_a)).await.0, 404);
    // A role cannot be given a relationship that does not belong to it.
    let wrong = json!({"user_id": w.tech_id, "relationship": "manager"});
    assert_eq!(w.ctx.post(&w.admin, &format!("/properties/{}/assignments", w.property_a), wrong).await.0, 422);
}

#[actix_web::test]
async fn invalid_input_uses_one_error_shape() {
    let w = world().await;
    for (path, status) in [
        ("/properties?sort=password_hash", 400),
        ("/properties?page=abc", 400),
        ("/properties/not-a-uuid", 404),
        ("/nowhere", 404),
    ] {
        let (s, v) = w.ctx.get(&w.admin, path).await;
        assert_eq!(s, status, "{path}: {v}");
        assert!(v["error"]["code"].is_string(), "{path}: {v}");
    }
    let page = w.ctx.fetch(&w.admin, "/properties?per_page=100000&page=-4&sort=code&order=desc").await;
    assert_eq!((page["per_page"].as_i64(), page["page"].as_i64()), (Some(100), Some(1)));
    assert_eq!(page["data"][0]["code"], "BBB");
    // LIKE wildcards in a search term are literal.
    assert_eq!(total(&w.ctx.fetch(&w.admin, "/properties?q=%25").await), 0);
    let bad = w.lease_body(&w.unit_a1, &w.tenant_a, today(), today());
    assert_eq!(w.ctx.post(&w.manager, "/leases", bad).await.0, 422);
    let mut bad = w.lease_body(&w.unit_a1, &w.tenant_a, today(), months(6));
    bad["rent_amount"] = json!("-5");
    assert_eq!(w.ctx.post(&w.manager, "/leases", bad).await.0, 422);
}
