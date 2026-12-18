mod common;
use common::*;
use serde_json::{json, Value};
use std::sync::{Arc, Barrier};
use tenancyos::auth::{AuthUser, Role};

async fn unit_status(w: &World, unit: &str) -> String {
    w.ctx.fetch(&w.manager, &format!("/units/{unit}")).await["status"].as_str().unwrap().to_string()
}

#[actix_web::test]
async fn activation_builds_schedule_and_history() {
    let w = world().await;
    let draft = w.draft(&w.unit_a1, &w.tenant_a, months(-1), months(11).pred_opt().unwrap()).await;
    assert_eq!(unit_status(&w, &w.unit_a1).await, "available");
    assert!(w.invoices(&draft).await.is_empty());
    let stale = json!({"version": 99});
    assert_eq!(w.ctx.post(&w.manager, &format!("/leases/{}/activate", id(&draft)), stale).await.0, 409);
    let lease = w.ctx.ok(&w.manager, &format!("/leases/{}/activate", id(&draft)), json!({"version": 1})).await;
    assert_eq!(lease["status"], "active");
    assert_eq!(w.invoices(&lease).await.len(), 12);
    assert_eq!(unit_status(&w, &w.unit_a1).await, "occupied");
    let history = w.ctx.fetch(&w.manager, &format!("/leases/{}/history", id(&lease))).await;
    assert_eq!(history.as_array().unwrap().len(), 2);
}

#[actix_web::test]
async fn overlapping_leases_are_rejected_at_the_boundaries() {
    let w = world().await;
    let end = months(6);
    w.active(&w.unit_a1, &w.tenant_a, today(), end).await;
    // Sharing even one day is an overlap.
    let clash = w.lease_body(&w.unit_a1, &w.tenant_a2, end, months(12));
    assert_eq!(w.ctx.post(&w.manager, "/leases", clash).await.0, 409);
    // Starting the next day is fine, and the unit shows occupied rather than reserved.
    w.active(&w.unit_a1, &w.tenant_a2, end.succ_opt().unwrap(), months(12)).await;
    assert_eq!(unit_status(&w, &w.unit_a1).await, "occupied");
    // Two drafts may compete; only the first activation wins.
    let first = w.draft(&w.unit_a2, &w.tenant_a, today(), months(6)).await;
    let second = w.draft(&w.unit_a2, &w.tenant_a2, months(1), months(7)).await;
    w.ctx.ok(&w.manager, &format!("/leases/{}/activate", id(&first)), json!({"version": 1})).await;
    assert_eq!(
        w.ctx.post(&w.manager, &format!("/leases/{}/activate", id(&second)), json!({"version": 1})).await.0,
        409
    );
}

#[actix_web::test]
async fn concurrent_activations_let_the_unit_only_once() {
    let w = world().await;
    let drafts = [
        w.draft(&w.unit_a1, &w.tenant_a, today(), months(6)).await,
        w.draft(&w.unit_a1, &w.tenant_a2, today(), months(6)).await,
    ];
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = drafts
        .iter()
        .map(|d| {
            let (pool, barrier) = (w.ctx.state.pool.clone(), barrier.clone());
            let who = AuthUser { id: w.manager_id, role: Role::Manager, session_id: uuid::Uuid::nil() };
            let lease = id(d).parse().unwrap();
            std::thread::spawn(move || {
                let mut c = pool.get().unwrap();
                barrier.wait();
                let version = serde_json::from_value(json!({"version": 1})).unwrap();
                tenancyos::services::leases::activate(&mut c, &who, lease, version).is_ok()
            })
        })
        .collect();
    let won = handles.into_iter().map(|h| h.join().unwrap()).filter(|ok| *ok).count();
    assert_eq!(won, 1);
}

#[actix_web::test]
async fn renewal_carries_the_deposit_and_can_be_cancelled() {
    let w = world().await;
    let old = w.active(&w.unit_a1, &w.tenant_a, months(-11), months(1)).await;
    w.ctx
        .ok(
            &w.finance,
            &format!("/leases/{}/deposit", id(&old)),
            json!({"kind": "received", "amount": "2000.00", "reason": "Deposit"}),
        )
        .await;
    let new = w
        .ctx
        .ok(
            &w.manager,
            &format!("/leases/{}/renew", id(&old)),
            json!({"end_date": months(13), "rent_amount": "1100.00", "version": old["version"]}),
        )
        .await;
    assert_eq!(new["start_date"].as_str().unwrap(), months(1).succ_opt().unwrap().to_string());
    assert_eq!(new["renewed_from"], old["id"]);
    let held = |lease: &Value| format!("/leases/{}/deposit", id(lease));
    assert_eq!(num(&w.ctx.fetch(&w.finance, &held(&old)).await["held"]), 0.0);
    assert_eq!(num(&w.ctx.fetch(&w.finance, &held(&new)).await["held"]), 2000.0);
    let old_now = w.ctx.fetch(&w.manager, &format!("/leases/{}", id(&old))).await;
    assert_eq!(old_now["status"], "renewed");
    // It cannot be renewed twice.
    let again = json!({"end_date": months(14), "version": old_now["version"]});
    assert_eq!(w.ctx.post(&w.manager, &format!("/leases/{}/renew", id(&old)), again).await.0, 409);

    w.ctx.ok(&w.manager, &format!("/leases/{}/cancel", id(&new)), json!({"version": new["version"]})).await;
    let restored = w.ctx.fetch(&w.manager, &format!("/leases/{}", id(&old))).await;
    assert_eq!(restored["status"], "active");
    assert_eq!(num(&w.ctx.fetch(&w.finance, &held(&old)).await["held"]), 2000.0);
}

#[actix_web::test]
async fn termination_prorates_and_voids_future_rent() {
    let w = world().await;
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-2), months(10)).await;
    let outside = json!({"terminated_on": months(11), "reason": "x", "version": lease["version"]});
    assert_eq!(w.ctx.post(&w.manager, &format!("/leases/{}/terminate", id(&lease)), outside).await.0, 422);
    let done = w
        .ctx
        .ok(
            &w.manager,
            &format!("/leases/{}/terminate", id(&lease)),
            json!({"terminated_on": today(), "reason": "Moving away", "version": lease["version"]}),
        )
        .await;
    assert_eq!(done["status"], "terminated");
    let invoices = w.invoices(&lease).await;
    let live: Vec<_> = invoices.iter().filter(|i| i["status"] != "void").collect();
    assert_eq!(live.len(), 3);
    // Only the first day of the third period is chargeable.
    assert!(num(&live[2]["amount"]) < 40.0, "{}", live[2]);
    // Once the lease has ended the tenant is recorded as a former resident.
    w.ctx.ok(&w.manager, "/jobs/run", json!({})).await;
    let tenant = w.ctx.fetch(&w.manager, &format!("/tenants/{}", w.tenant_a)).await;
    assert_eq!(tenant["properties"][0]["relationship"], "resident", "still resident on the last day");
    // The unit is free again from tomorrow.
    w.active(&w.unit_a1, &w.tenant_a2, today().succ_opt().unwrap(), months(6)).await;
}

#[actix_web::test]
async fn expiry_job_is_idempotent_and_frees_the_unit() {
    let w = world().await;
    // Activation refuses ended terms, so age an active lease directly.
    let lease = w.active(&w.unit_a1, &w.tenant_a, months(-6), months(1)).await;
    {
        use diesel::prelude::*;
        use tenancyos::schema::leases;
        let mut c = w.ctx.state.pool.get().unwrap();
        diesel::update(leases::table.find(id(&lease).parse::<uuid::Uuid>().unwrap()))
            .set(leases::end_date.eq(days(-1)))
            .execute(&mut c)
            .unwrap();
    }
    let first = w.ctx.ok(&w.manager, "/jobs/run", json!({})).await;
    assert_eq!(first["leases_expired"], 1);
    let second = w.ctx.ok(&w.manager, "/jobs/run", json!({})).await;
    assert_eq!((second["leases_expired"].as_i64(), second["notifications_created"].as_i64()), (Some(0), Some(0)));
    assert_eq!(unit_status(&w, &w.unit_a1).await, "available");
    let history = w.ctx.fetch(&w.manager, &format!("/tenants/{}/history", w.tenant_a)).await;
    assert!(history.as_array().unwrap().iter().any(|e| e["event_type"] == "lease_expired"));
    let tenant = w.ctx.fetch(&w.manager, &format!("/tenants/{}", w.tenant_a)).await;
    assert_eq!(tenant["properties"][0]["relationship"], "former");
}
