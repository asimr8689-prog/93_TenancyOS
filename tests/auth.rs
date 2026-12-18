mod common;
use actix_web::http::Method;
use common::*;
use serde_json::json;

#[actix_web::test]
async fn registration_login_logout() {
    let ctx = Ctx::new();
    let body = json!({"email": "New@Example.com", "password": "Str0ng-enough", "full_name": "New Person"});
    let (s, v) = ctx.send(Method::POST, "/auth/register", None, Some(body.clone()), None).await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(v["user"]["role"], "tenant");
    assert_eq!(v["user"]["email"], "new@example.com");
    assert!(v["user"].get("password_hash").is_none());
    let token = v["token"].as_str().unwrap().to_string();

    let (s, v) = ctx.send(Method::POST, "/auth/register", None, Some(body), None).await;
    assert_eq!((s, v["error"]["code"].as_str()), (409, Some("conflict")));

    // A role cannot be smuggled into sign-up.
    let sneaky = json!({"email": "x@example.com", "password": "Str0ng-enough", "full_name": "X", "role": "admin"});
    assert_eq!(ctx.send(Method::POST, "/auth/register", None, Some(sneaky), None).await.0, 400);

    let weak = json!({"email": "bad", "password": "short", "full_name": " "});
    let (s, v) = ctx.send(Method::POST, "/auth/register", None, Some(weak), None).await;
    assert_eq!(s, 422);
    for field in ["email", "password", "full_name"] {
        assert!(v["error"]["details"].get(field).is_some(), "{field}: {v}");
    }

    assert_eq!(ctx.fetch(&token, "/auth/me").await["user"]["email"], "new@example.com");
    ctx.ok(&token, "/auth/logout", json!({})).await;
    assert_eq!(ctx.get(&token, "/auth/me").await.0, 401);
}

#[actix_web::test]
async fn bad_credentials_lock_the_account() {
    let ctx = Ctx::new();
    ctx.user("lock@test.example", tenancyos::auth::Role::Tenant);
    let wrong = json!({"email": "lock@test.example", "password": "nope"});
    for _ in 0..5 {
        assert_eq!(ctx.send(Method::POST, "/auth/login", None, Some(wrong.clone()), None).await.0, 401);
    }
    let right = json!({"email": "lock@test.example", "password": PASSWORD});
    let (s, v) = ctx.send(Method::POST, "/auth/login", None, Some(right), None).await;
    assert_eq!(s, 401);
    assert!(v["error"]["message"].as_str().unwrap().contains("locked"));
}

#[actix_web::test]
async fn missing_or_forged_tokens_are_rejected() {
    let ctx = Ctx::new();
    assert_eq!(ctx.send(Method::GET, "/properties", None, None, None).await.0, 401);
    assert_eq!(ctx.get("not.a.token", "/properties").await.0, 401);
    let forged = tenancyos::auth::jwt::issue(
        "wrong-secret-wrong-secret-wrong-secret",
        uuid::Uuid::new_v4(),
        uuid::Uuid::new_v4(),
        5,
    )
    .unwrap();
    assert_eq!(ctx.get(&forged, "/properties").await.0, 401);
}

#[actix_web::test]
async fn suspension_and_role_change_apply_immediately() {
    let w = world().await;
    let me = w.ctx.fetch(&w.coordinator, "/auth/me").await;
    let path = format!("/users/{}", me["user"]["id"].as_str().unwrap());
    // Only administrators manage users.
    let patch = json!({"status": "suspended"});
    assert_eq!(w.ctx.send(Method::PATCH, &path, Some(&w.manager), Some(patch.clone()), None).await.0, 403);
    assert_eq!(w.ctx.send(Method::PATCH, &path, Some(&w.admin), Some(patch), None).await.0, 200);
    assert_eq!(w.ctx.get(&w.coordinator, "/auth/me").await.0, 401);
    let roles = w.ctx.fetch(&w.admin, "/roles").await;
    assert_eq!(roles.as_array().unwrap().len(), 8);
}
