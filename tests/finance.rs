mod common;
use actix_web::http::Method;
use common::*;
use serde_json::{json, Value};
use std::sync::{Arc, Barrier};
use tenancyos::auth::{AuthUser, Role};

fn pay(invoice: &Value, amount: &str, reference: &str) -> Value {
    json!({"invoice_id": invoice["id"], "amount": amount, "method": "bank_transfer", "reference": reference})
}

#[actix_web::test]
async fn partial_payments_balances_and_reversal() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-2), months(10).pred_opt().unwrap()).await;
    let first = w.invoices(&lease).await[0].clone();
    let (s, p) = w.ctx.pay(&w.finance, "payment-key-001", pay(&first, "400.00", "T1")).await;
    assert_eq!(s, 201, "{p}");
    let invoice = w.ctx.fetch(&w.finance, &format!("/invoices/{}", id(&first))).await;
    assert_eq!((invoice["status"].as_str(), num(&invoice["amount_paid"])), (Some("partially_paid"), 400.0));
    assert_eq!(w.ctx.pay(&w.finance, "payment-key-002", pay(&first, "600.01", "T2")).await.0, 422);

    let balance = w.ctx.fetch(&w.finance, &format!("/leases/{}/balance", id(&lease))).await;
    // Three periods have started: two overdue, one due today.
    assert_eq!(num(&balance[0]["due_now"]), 2600.0);
    assert_eq!(num(&balance[0]["overdue"]), 1600.0);
    assert_eq!(num(&balance[0]["upcoming"]), 9000.0);

    let reverse = format!("/payments/{}/reverse", id(&p));
    w.ctx.ok(&w.finance, &reverse, json!({"reason": "Bounced"})).await;
    assert_eq!(w.ctx.post(&w.finance, &reverse, json!({"reason": "Again"})).await.0, 409);
    let invoice = w.ctx.fetch(&w.finance, &format!("/invoices/{}", id(&first))).await;
    assert_eq!((invoice["status"].as_str(), num(&invoice["amount_paid"])), (Some("open"), 0.0));
}

#[actix_web::test]
async fn duplicate_payments_are_prevented() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-1), months(11)).await;
    let first = w.invoices(&lease).await[0].clone();
    assert_eq!(w.ctx.post(&w.finance, "/payments", pay(&first, "100.00", "D1")).await.0, 400); // no key
    let (s1, a) = w.ctx.pay(&w.finance, "replay-key-0001", pay(&first, "100.00", "D1")).await;
    let (s2, b) = w.ctx.pay(&w.finance, "replay-key-0001", pay(&first, "100.00", "D1")).await;
    assert_eq!((s1, s2), (201, 200));
    assert_eq!(a["id"], b["id"]);
    // Same key, different payment.
    assert_eq!(w.ctx.pay(&w.finance, "replay-key-0001", pay(&first, "101.00", "D1")).await.0, 409);
    // Same bank reference under a new key.
    assert_eq!(w.ctx.pay(&w.finance, "replay-key-0002", pay(&first, "100.00", "D1")).await.0, 409);
    let invoice = w.ctx.fetch(&w.finance, &format!("/invoices/{}", id(&first))).await;
    assert_eq!(num(&invoice["amount_paid"]), 100.0);
}

#[actix_web::test]
async fn concurrent_payments_cannot_overpay() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, today(), months(6)).await;
    let invoice = w.invoices(&lease).await[0].clone();
    let me = w.ctx.fetch(&w.finance, "/auth/me").await;
    let finance: uuid::Uuid = me["user"]["id"].as_str().unwrap().parse().unwrap();
    let barrier = Arc::new(Barrier::new(4));
    let handles: Vec<_> = (0..4)
        .map(|n| {
            let (pool, barrier) = (w.ctx.state.pool.clone(), barrier.clone());
            let body = pay(&invoice, "700.00", &format!("RACE-{n}"));
            std::thread::spawn(move || {
                let mut c = pool.get().unwrap();
                let who = AuthUser { id: finance, role: Role::Finance, session_id: uuid::Uuid::nil() };
                barrier.wait();
                tenancyos::services::finance::record_payment(
                    &mut c,
                    &who,
                    &format!("race-key-{n:04}"),
                    serde_json::from_value(body).unwrap(),
                )
                .is_ok()
            })
        })
        .collect();
    let results: Vec<bool> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|ok| **ok).count(), 1);
    let after = w.ctx.fetch(&w.finance, &format!("/invoices/{}", id(&invoice))).await;
    assert_eq!(num(&after["amount_paid"]), 700.0);
}

#[actix_web::test]
async fn late_fees_apply_once_after_grace() {
    let w = world().await;
    let overdue = w.active(&w.unit_a1, &w.tenant_a, days(-10), months(6)).await;
    // Two days late is still within the three-day grace period.
    let graced = w.active(&w.unit_a2, &w.tenant_a2, days(-2), months(6)).await;
    let first = w.ctx.ok(&w.finance, "/billing/late-fees", json!({})).await;
    assert_eq!(first["created"].as_array().unwrap().len(), 1);
    assert_eq!(first["created"][0]["lease_id"], overdue["id"]);
    assert_eq!(num(&first["created"][0]["amount"]), 50.0);
    let second = w.ctx.ok(&w.finance, "/billing/late-fees", json!({})).await;
    assert!(second["created"].as_array().unwrap().is_empty());
    assert!(w.invoices(&graced).await.iter().all(|i| i["kind"] == "rent"));
}

#[actix_web::test]
async fn deposit_ledger_rules_and_refunds() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-1), months(11)).await;
    let path = format!("/leases/{}/deposit", id(&lease));
    let tx = |kind: &str, amount: &str| json!({"kind": kind, "amount": amount, "reason": "test"});
    assert_eq!(w.ctx.post(&w.finance, &path, tx("received", "2000.01")).await.0, 422);
    w.ctx.ok(&w.finance, &path, tx("received", "2000.00")).await;
    assert_eq!(w.ctx.post(&w.finance, &path, tx("refund", "1.00")).await.0, 409); // still active
    assert_eq!(w.ctx.post(&w.finance, &path, tx("deduction", "2500.00")).await.0, 422);
    w.ctx.ok(&w.finance, &path, tx("deduction", "300.00")).await;
    w.ctx
        .ok(
            &w.manager,
            &format!("/leases/{}/terminate", id(&lease)),
            json!({"terminated_on": today(), "reason": "End", "version": lease["version"]}),
        )
        .await;
    assert_eq!(w.ctx.post(&w.finance, &path, tx("refund", "1700.01")).await.0, 422);
    w.ctx.ok(&w.finance, &path, tx("refund", "1700.00")).await;
    let ledger = w.ctx.fetch(&w.finance, &path).await;
    assert_eq!(num(&ledger["held"]), 0.0);
    assert_eq!(w.ctx.fetch(&w.finance, "/refunds").await["total"], 1);
}

#[actix_web::test]
async fn tenant_simulated_payment() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, today(), months(6)).await;
    let invoice = w.invoices(&lease).await[0].clone();
    let body = |outcome: &str| json!({"invoice_id": invoice["id"], "amount": "1000.00", "outcome": outcome});
    let send = |outcome: &str, key: &'static str| {
        w.ctx.send(Method::POST, "/payments/simulate", Some(&w.tenant), Some(body(outcome)), Some(key))
    };
    assert_eq!(send("decline", "sim-key-00001").await.0, 422);
    let (s, p) = send("success", "sim-key-00002").await;
    assert_eq!((s, p["method"].as_str()), (201, Some("card_simulated")), "{p}");
    assert_eq!(send("success", "sim-key-00002").await.0, 200);
    assert_eq!(send("success", "sim-key-00003").await.0, 409); // already paid
    assert_eq!(w.ctx.fetch(&w.tenant, "/payments").await["total"], 1);
}
