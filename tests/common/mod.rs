//! Each test gets its own freshly migrated PostgreSQL database, dropped afterwards.
#![allow(dead_code)]
use actix_web::{http::Method, test, web, App};
use chrono::{Days, Months, NaiveDate, Utc};
use diesel::{Connection, PgConnection, RunQueryDsl};
use serde_json::{json, Value};
use tenancyos::{
    app::{self, AppState},
    auth::Role,
    config::Config,
    db,
    services::accounts,
};
use uuid::Uuid;

pub const PASSWORD: &str = "Test-pass-12345";

pub struct Ctx {
    pub state: web::Data<AppState>,
    admin_url: String,
    db_name: String,
}

impl Drop for Ctx {
    fn drop(&mut self) {
        if let Ok(mut c) = PgConnection::establish(&self.admin_url) {
            let _ = diesel::sql_query(format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.db_name)).execute(&mut c);
        }
    }
}

pub fn today() -> NaiveDate {
    Utc::now().date_naive()
}
pub fn months(n: i32) -> NaiveDate {
    if n >= 0 {
        today().checked_add_months(Months::new(n as u32)).unwrap()
    } else {
        today().checked_sub_months(Months::new(n.unsigned_abs())).unwrap()
    }
}
pub fn days(n: i64) -> NaiveDate {
    if n >= 0 {
        today().checked_add_days(Days::new(n as u64)).unwrap()
    } else {
        today().checked_sub_days(Days::new(n.unsigned_abs())).unwrap()
    }
}
pub fn id(v: &Value) -> String {
    v["id"].as_str().unwrap_or_else(|| panic!("no id in {v}")).to_string()
}
/// Money arrives as a decimal string.
pub fn num(v: &Value) -> f64 {
    v.as_str().unwrap_or_else(|| panic!("not a decimal string: {v}")).parse().unwrap()
}

impl Ctx {
    pub fn new() -> Self {
        let admin_url = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a PostgreSQL role that can create databases");
        let db_name = format!("tenancyos_test_{}", Uuid::new_v4().simple());
        let mut c = PgConnection::establish(&admin_url).expect("cannot reach TEST_DATABASE_URL");
        diesel::sql_query(format!("CREATE DATABASE {db_name}")).execute(&mut c).unwrap();
        let (base, _) = admin_url.rsplit_once('/').unwrap();
        let url = format!("{base}/{db_name}");
        let pool = db::pool(&url, 6).unwrap();
        db::migrate(&pool).unwrap();
        let config = Config {
            database_url: url,
            jwt_secret: "test-secret-test-secret-test-secret-1234".into(),
            jwt_ttl_minutes: 60,
            bind_addr: String::new(),
            app_env: "test".into(),
            cors_origins: vec![],
            db_pool_size: 6,
            job_interval_minutes: 0,
            log_json: false,
        };
        Ctx { state: web::Data::new(AppState { pool, config }), admin_url, db_name }
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        key: Option<&str>,
    ) -> (u16, Value) {
        let service = test::init_service(App::new().configure(app::configure(self.state.clone()))).await;
        let mut req = test::TestRequest::default().method(method).uri(&format!("/api/v1{path}"));
        if let Some(t) = token {
            req = req.insert_header(("Authorization", format!("Bearer {t}")));
        }
        if let Some(k) = key {
            req = req.insert_header(("Idempotency-Key", k.to_string()));
        }
        if let Some(b) = body {
            req = req.set_json(b);
        }
        let response = test::call_service(&service, req.to_request()).await;
        let status = response.status().as_u16();
        let bytes = test::read_body(response).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    pub async fn get(&self, token: &str, path: &str) -> (u16, Value) {
        self.send(Method::GET, path, Some(token), None, None).await
    }
    pub async fn post(&self, token: &str, path: &str, body: Value) -> (u16, Value) {
        self.send(Method::POST, path, Some(token), Some(body), None).await
    }
    pub async fn put(&self, token: &str, path: &str, body: Value) -> (u16, Value) {
        self.send(Method::PUT, path, Some(token), Some(body), None).await
    }
    pub async fn pay(&self, token: &str, key: &str, body: Value) -> (u16, Value) {
        self.send(Method::POST, "/payments", Some(token), Some(body), Some(key)).await
    }
    /// GET that must succeed.
    pub async fn fetch(&self, token: &str, path: &str) -> Value {
        let (s, v) = self.get(token, path).await;
        assert_eq!(s, 200, "GET {path}: {v}");
        v
    }
    /// POST that must succeed.
    pub async fn ok(&self, token: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.post(token, path, body).await;
        assert!(s == 200 || s == 201, "POST {path}: {s} {v}");
        v
    }

    pub fn user(&self, email: &str, role: Role) -> Uuid {
        let mut c = self.state.pool.get().unwrap();
        accounts::create_user(&mut c, email, PASSWORD, email, None, role).unwrap().id
    }
    pub async fn login(&self, email: &str) -> String {
        let (s, v) = self
            .send(Method::POST, "/auth/login", None, Some(json!({"email": email, "password": PASSWORD})), None)
            .await;
        assert_eq!(s, 200, "login {email}: {v}");
        v["token"].as_str().unwrap().to_string()
    }
}

/// Property A is staffed by the main team; property B by `manager2`/`owner2` only.
pub struct World {
    pub ctx: Ctx,
    pub admin: String,
    pub manager: String,
    pub manager2: String,
    pub finance: String,
    pub coordinator: String,
    pub tech: String,
    pub tech2: String,
    pub owner: String,
    pub auditor: String,
    pub tenant: String,
    pub tenant2: String,
    pub tech_id: Uuid,
    pub manager_id: Uuid,
    pub property_a: String,
    pub property_b: String,
    pub unit_a1: String,
    pub unit_a2: String,
    pub unit_b1: String,
    pub tenant_a: String,
    pub tenant_a2: String,
}

pub async fn world() -> World {
    let ctx = Ctx::new();
    let mut ids = std::collections::HashMap::new();
    let mut tokens = std::collections::HashMap::new();
    for (name, role) in [
        ("admin", Role::Admin),
        ("manager", Role::Manager),
        ("manager2", Role::Manager),
        ("finance", Role::Finance),
        ("coordinator", Role::Coordinator),
        ("tech", Role::Technician),
        ("tech2", Role::Technician),
        ("owner", Role::Owner),
        ("owner2", Role::Owner),
        ("auditor", Role::Auditor),
        ("tenant", Role::Tenant),
        ("tenant2", Role::Tenant),
    ] {
        let email = format!("{name}@test.example");
        ids.insert(name, ctx.user(&email, role));
        tokens.insert(name, ctx.login(&email).await);
    }
    let t = |n: &str| tokens[n].clone();
    let admin = t("admin");

    let mut properties = Vec::new();
    for code in ["AAA", "BBB"] {
        let p = ctx
            .ok(
                &admin,
                "/properties",
                json!({
                    "code": code, "name": format!("Property {code}"), "property_type": "residential",
                    "address_line": "1 Test Road", "city": "Karachi", "country": "Pakistan", "currency": "PKR"
                }),
            )
            .await;
        properties.push(id(&p));
    }
    for (property, user, relationship) in [
        (0, "manager", "manager"),
        (0, "finance", "finance"),
        (0, "coordinator", "maintenance"),
        (0, "owner", "owner"),
        (0, "auditor", "auditor"),
        (1, "manager2", "manager"),
        (1, "owner2", "owner"),
    ] {
        ctx.ok(
            &admin,
            &format!("/properties/{}/assignments", properties[property]),
            json!({"user_id": ids[user], "relationship": relationship}),
        )
        .await;
    }
    let mut units = Vec::new();
    for (property, number) in [(0, "101"), (0, "102"), (1, "201")] {
        let u = ctx.ok(&admin, &format!("/properties/{}/units", properties[property]), json!({
            "unit_number": number, "unit_type": "apartment", "bedrooms": 2, "bathrooms": 1, "market_rent": "1000.00"
        })).await;
        units.push(id(&u));
    }
    let mut tenants = Vec::new();
    for name in ["tenant", "tenant2"] {
        let record = ctx.ok(&t("manager"), "/tenants", json!({
            "property_id": properties[0], "full_name": name, "email": format!("{name}@test.example"), "phone": "0300000000"
        })).await;
        ctx.ok(
            &t("manager"),
            &format!("/tenants/{}/account", id(&record)),
            json!({"email": format!("{name}@test.example")}),
        )
        .await;
        tenants.push(id(&record));
    }
    World {
        manager: t("manager"),
        manager2: t("manager2"),
        finance: t("finance"),
        coordinator: t("coordinator"),
        tech: t("tech"),
        tech2: t("tech2"),
        owner: t("owner"),
        auditor: t("auditor"),
        tenant: t("tenant"),
        tenant2: t("tenant2"),
        tech_id: ids["tech"],
        manager_id: ids["manager"],
        property_a: properties[0].clone(),
        property_b: properties[1].clone(),
        unit_a1: units[0].clone(),
        unit_a2: units[1].clone(),
        unit_b1: units[2].clone(),
        tenant_a: tenants[0].clone(),
        tenant_a2: tenants[1].clone(),
        admin,
        ctx,
    }
}

impl World {
    pub fn lease_body(&self, unit: &str, tenant: &str, start: NaiveDate, end: NaiveDate) -> Value {
        json!({
            "unit_id": unit, "tenant_id": tenant, "start_date": start, "end_date": end,
            "rent_amount": "1000.00", "payment_frequency": "monthly", "security_deposit": "2000.00",
            "late_fee_type": "flat", "late_fee_value": "50.00", "grace_days": 3
        })
    }
    pub async fn draft(&self, unit: &str, tenant: &str, start: NaiveDate, end: NaiveDate) -> Value {
        self.ctx.ok(&self.manager, "/leases", self.lease_body(unit, tenant, start, end)).await
    }
    pub async fn active(&self, unit: &str, tenant: &str, start: NaiveDate, end: NaiveDate) -> Value {
        let lease = self.draft(unit, tenant, start, end).await;
        self.ctx
            .ok(&self.manager, &format!("/leases/{}/activate", id(&lease)), json!({"version": lease["version"]}))
            .await
    }
    pub async fn invoices(&self, lease: &Value) -> Vec<Value> {
        let page = self.ctx.fetch(&self.finance, &format!("/invoices?lease_id={}&per_page=100", id(lease))).await;
        page["data"].as_array().unwrap().clone()
    }
}
