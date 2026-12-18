//! Application assembly: shared state, routes and the OpenAPI document.
use actix_web::{get, web, HttpResponse};
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};
use utoipa_actix_web::{service_config::ServiceConfig, AppExt};

use crate::config::Config;
use crate::db::{self, DbPool};
use crate::errors::{AppError, AppResult};
use crate::handlers::{accounts, finance, leasing, maintenance, properties, system};
use crate::middleware;

pub struct AppState {
    pub pool: DbPool,
    pub config: Config,
}

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, api: &mut utoipa::openapi::OpenApi) {
        api.components.get_or_insert_with(Default::default).add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).bearer_format("JWT").build()),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "TenancyOS API", description = "Property rental and lease management"),
    modifiers(&BearerAuth),
    security(("bearer" = []))
)]
struct ApiDoc;

/// Liveness plus a database round trip.
#[get("/health")]
async fn health(state: web::Data<AppState>) -> AppResult<HttpResponse> {
    db::run(&state.pool, |c| {
        diesel::RunQueryDsl::execute(diesel::sql_query("SELECT 1"), c)?;
        Ok(())
    })
    .await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "ok"})))
}

fn routes(cfg: &mut ServiceConfig) {
    cfg.service(accounts::register)
        .service(accounts::login)
        .service(accounts::logout)
        .service(accounts::me)
        .service(accounts::update_profile)
        .service(accounts::change_password)
        .service(accounts::list_users)
        .service(accounts::create_user)
        .service(accounts::get_user)
        .service(accounts::update_user)
        .service(accounts::list_roles)
        .service(properties::list_properties)
        .service(properties::create_property)
        .service(properties::get_property)
        .service(properties::update_property)
        .service(properties::list_assignments)
        .service(properties::create_assignment)
        .service(properties::end_assignment)
        .service(properties::create_building)
        .service(properties::set_property_amenities)
        .service(properties::create_unit)
        .service(properties::list_units)
        .service(properties::get_unit)
        .service(properties::update_unit)
        .service(properties::create_room)
        .service(properties::set_unit_amenities)
        .service(properties::list_amenities)
        .service(properties::create_amenity)
        .service(leasing::list_tenants)
        .service(leasing::create_tenant)
        .service(leasing::get_tenant)
        .service(leasing::update_tenant)
        .service(leasing::verify_tenant)
        .service(leasing::link_tenant_account)
        .service(leasing::tenant_history)
        .service(leasing::tenant_balance)
        .service(leasing::list_leases)
        .service(leasing::create_lease)
        .service(leasing::get_lease)
        .service(leasing::update_lease)
        .service(leasing::activate_lease)
        .service(leasing::renew_lease)
        .service(leasing::terminate_lease)
        .service(leasing::cancel_lease)
        .service(leasing::lease_history)
        .service(leasing::list_documents)
        .service(leasing::create_document)
        .service(finance::list_invoices)
        .service(finance::create_charge)
        .service(finance::get_invoice)
        .service(finance::void_invoice)
        .service(finance::apply_late_fees)
        .service(finance::list_payments)
        .service(finance::record_payment)
        .service(finance::simulate_payment)
        .service(finance::reverse_payment)
        .service(finance::lease_balance)
        .service(finance::deposit_ledger)
        .service(finance::create_deposit_transaction)
        .service(finance::list_refunds)
        .service(maintenance::list_requests)
        .service(maintenance::create_request)
        .service(maintenance::get_request)
        .service(maintenance::triage_request)
        .service(maintenance::close_request)
        .service(maintenance::confirm_request)
        .service(maintenance::create_work_order)
        .service(maintenance::list_technicians)
        .service(maintenance::list_work_orders)
        .service(maintenance::update_work_order)
        .service(maintenance::list_inspections)
        .service(maintenance::create_inspection)
        .service(maintenance::get_inspection)
        .service(maintenance::record_inspection_items)
        .service(maintenance::complete_inspection)
        .service(maintenance::cancel_inspection)
        .service(maintenance::create_damage)
        .service(maintenance::resolve_damage)
        .service(maintenance::charge_damage)
        .service(maintenance::list_vendors)
        .service(maintenance::create_vendor)
        .service(maintenance::get_vendor)
        .service(maintenance::update_vendor)
        .service(maintenance::vendor_history)
        .service(system::list_notifications)
        .service(system::read_notification)
        .service(system::read_all_notifications)
        .service(system::run_jobs)
        .service(system::occupancy_report)
        .service(system::financial_report)
        .service(system::rental_income_report)
        .service(system::outstanding_report)
        .service(system::lease_expiry_report)
        .service(system::maintenance_cost_report)
        .service(system::performance_report)
        .service(system::tenancy_report)
        .service(system::list_audit);
}

/// Same handlers on a plain Actix config.
fn register(cfg: &mut web::ServiceConfig) {
    cfg.service(accounts::register)
        .service(accounts::login)
        .service(accounts::logout)
        .service(accounts::me)
        .service(accounts::update_profile)
        .service(accounts::change_password)
        .service(accounts::list_users)
        .service(accounts::create_user)
        .service(accounts::get_user)
        .service(accounts::update_user)
        .service(accounts::list_roles)
        .service(properties::list_properties)
        .service(properties::create_property)
        .service(properties::get_property)
        .service(properties::update_property)
        .service(properties::list_assignments)
        .service(properties::create_assignment)
        .service(properties::end_assignment)
        .service(properties::create_building)
        .service(properties::set_property_amenities)
        .service(properties::create_unit)
        .service(properties::list_units)
        .service(properties::get_unit)
        .service(properties::update_unit)
        .service(properties::create_room)
        .service(properties::set_unit_amenities)
        .service(properties::list_amenities)
        .service(properties::create_amenity)
        .service(leasing::list_tenants)
        .service(leasing::create_tenant)
        .service(leasing::get_tenant)
        .service(leasing::update_tenant)
        .service(leasing::verify_tenant)
        .service(leasing::link_tenant_account)
        .service(leasing::tenant_history)
        .service(leasing::tenant_balance)
        .service(leasing::list_leases)
        .service(leasing::create_lease)
        .service(leasing::get_lease)
        .service(leasing::update_lease)
        .service(leasing::activate_lease)
        .service(leasing::renew_lease)
        .service(leasing::terminate_lease)
        .service(leasing::cancel_lease)
        .service(leasing::lease_history)
        .service(leasing::list_documents)
        .service(leasing::create_document)
        .service(finance::list_invoices)
        .service(finance::create_charge)
        .service(finance::get_invoice)
        .service(finance::void_invoice)
        .service(finance::apply_late_fees)
        .service(finance::list_payments)
        .service(finance::record_payment)
        .service(finance::simulate_payment)
        .service(finance::reverse_payment)
        .service(finance::lease_balance)
        .service(finance::deposit_ledger)
        .service(finance::create_deposit_transaction)
        .service(finance::list_refunds)
        .service(maintenance::list_requests)
        .service(maintenance::create_request)
        .service(maintenance::get_request)
        .service(maintenance::triage_request)
        .service(maintenance::close_request)
        .service(maintenance::confirm_request)
        .service(maintenance::create_work_order)
        .service(maintenance::list_technicians)
        .service(maintenance::list_work_orders)
        .service(maintenance::update_work_order)
        .service(maintenance::list_inspections)
        .service(maintenance::create_inspection)
        .service(maintenance::get_inspection)
        .service(maintenance::record_inspection_items)
        .service(maintenance::complete_inspection)
        .service(maintenance::cancel_inspection)
        .service(maintenance::create_damage)
        .service(maintenance::resolve_damage)
        .service(maintenance::charge_damage)
        .service(maintenance::list_vendors)
        .service(maintenance::create_vendor)
        .service(maintenance::get_vendor)
        .service(maintenance::update_vendor)
        .service(maintenance::vendor_history)
        .service(system::list_notifications)
        .service(system::read_notification)
        .service(system::read_all_notifications)
        .service(system::run_jobs)
        .service(system::occupancy_report)
        .service(system::financial_report)
        .service(system::rental_income_report)
        .service(system::outstanding_report)
        .service(system::lease_expiry_report)
        .service(system::maintenance_cost_report)
        .service(system::performance_report)
        .service(system::tenancy_report)
        .service(system::list_audit);
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    let (_, api) = actix_web::App::new()
        .into_utoipa_app()
        .openapi(ApiDoc::openapi())
        .service(utoipa_actix_web::scope("/api/v1").configure(routes))
        .split_for_parts();
    api
}

/// Registers every route. Used by the server and by the integration tests.
pub fn configure(state: web::Data<AppState>) -> impl FnOnce(&mut web::ServiceConfig) {
    move |cfg| {
        let document = openapi();
        cfg.app_data(state)
            .configure(middleware::extractor_config)
            .service(health)
            .service(
                web::scope("/api/v1")
                    .route(
                        "/openapi.json",
                        web::get().to(move || {
                            let document = document.clone();
                            async move { HttpResponse::Ok().json(document) }
                        }),
                    )
                    .configure(register),
            )
            .default_service(web::to(|| async { Err::<HttpResponse, _>(AppError::NotFound("Route")) }));
    }
}
