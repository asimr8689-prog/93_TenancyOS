//! One struct per table, used for reads, inserts, whole-row updates and JSON responses.
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::schema::*;

macro_rules! model {
    ($table:ident => $name:ident { $($(#[$m:meta])* $field:ident: $ty:ty,)* }) => {
        #[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset, Serialize, ToSchema)]
        #[diesel(table_name = $table, treat_none_as_null = true, check_for_backend(diesel::pg::Pg))]
        pub struct $name { $($(#[$m])* pub $field: $ty,)* }
    };
}

model!(users => User {
    id: Uuid, email: String,
    #[serde(skip_serializing)] password_hash: String,
    full_name: String, phone: Option<String>, role: String, status: String,
    #[serde(skip_serializing)] failed_logins: i32,
    #[serde(skip_serializing)] locked_until: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>, updated_at: DateTime<Utc>,
});

model!(sessions => Session {
    id: Uuid, user_id: Uuid, expires_at: DateTime<Utc>, revoked_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
});

model!(properties => Property {
    id: Uuid, code: String, name: String, property_type: String, address_line: String,
    city: String, region: Option<String>, postal_code: Option<String>, country: String,
    description: Option<String>, currency: String, status: String, version: i32,
    created_at: DateTime<Utc>,
});

model!(property_assignments => Assignment {
    id: Uuid, property_id: Uuid, user_id: Uuid, relationship: String,
    ownership_percent: Option<Decimal>, start_date: NaiveDate, end_date: Option<NaiveDate>,
});

model!(buildings => Building { id: Uuid, property_id: Uuid, name: String, floors: i32, });

model!(units => Unit {
    id: Uuid, property_id: Uuid, building_id: Option<Uuid>, unit_number: String, unit_type: String,
    bedrooms: i32, bathrooms: i32, area_sqm: Option<Decimal>, market_rent: Decimal,
    status: String, version: i32, created_at: DateTime<Utc>,
});

model!(rooms => Room {
    id: Uuid, unit_id: Uuid, name: String, room_type: String, area_sqm: Option<Decimal>,
});

model!(amenities => Amenity { id: Uuid, name: String, });

model!(tenants => Tenant {
    id: Uuid, user_id: Option<Uuid>, full_name: String, email: String, phone: String,
    emergency_name: Option<String>, emergency_phone: Option<String>,
    emergency_relation: Option<String>, verification_status: String,
    verification_note: Option<String>, created_at: DateTime<Utc>,
});

#[derive(Debug, Clone, Queryable, Selectable, Insertable, Serialize, ToSchema)]
#[diesel(table_name = tenant_properties, check_for_backend(diesel::pg::Pg))]
pub struct TenantProperty {
    pub tenant_id: Uuid,
    pub property_id: Uuid,
    pub relationship: String,
    pub since: NaiveDate,
}

model!(tenant_events => TenantEvent {
    id: Uuid, tenant_id: Uuid, property_id: Option<Uuid>, event_type: String, detail: String,
    actor_id: Option<Uuid>, created_at: DateTime<Utc>,
});

model!(leases => Lease {
    id: Uuid, lease_number: String, property_id: Uuid, unit_id: Uuid, tenant_id: Uuid,
    start_date: NaiveDate, end_date: NaiveDate, rent_amount: Decimal, payment_frequency: String,
    security_deposit: Decimal, late_fee_type: String, late_fee_value: Decimal, grace_days: i32,
    status: String, renewed_from: Option<Uuid>, terminated_on: Option<NaiveDate>,
    termination_reason: Option<String>, version: i32, created_by: Uuid,
    created_at: DateTime<Utc>,
});

model!(lease_history => LeaseEvent {
    id: Uuid, lease_id: Uuid, action: String, from_status: Option<String>, to_status: String,
    detail: Option<String>, actor_id: Option<Uuid>, created_at: DateTime<Utc>,
});

model!(lease_documents => LeaseDocument {
    id: Uuid, lease_id: Uuid, document_type: String, filename: String, content_type: String,
    size_bytes: i64, storage_reference: String, uploaded_by: Uuid, created_at: DateTime<Utc>,
});

model!(invoices => Invoice {
    id: Uuid, invoice_number: String, lease_id: Uuid, property_id: Uuid, tenant_id: Uuid,
    kind: String, parent_invoice_id: Option<Uuid>, description: String,
    period_start: Option<NaiveDate>, period_end: Option<NaiveDate>, due_date: NaiveDate,
    amount: Decimal, amount_paid: Decimal, status: String, created_at: DateTime<Utc>,
});

model!(payments => Payment {
    id: Uuid, receipt_number: String, invoice_id: Uuid, lease_id: Uuid, property_id: Uuid,
    tenant_id: Uuid, amount: Decimal, method: String, reference: Option<String>,
    idempotency_key: String, status: String, paid_on: NaiveDate, recorded_by: Uuid,
    reversed_at: Option<DateTime<Utc>>, reversal_reason: Option<String>,
    created_at: DateTime<Utc>,
});

model!(deposit_transactions => DepositTransaction {
    id: Uuid, lease_id: Uuid, property_id: Uuid, kind: String, amount: Decimal, reason: String,
    reference: Option<String>, damage_report_id: Option<Uuid>, recorded_by: Uuid,
    created_at: DateTime<Utc>,
});

model!(vendors => Vendor {
    id: Uuid, name: String, contact_name: Option<String>, email: Option<String>, phone: String,
    status: String, created_at: DateTime<Utc>,
});

model!(maintenance_requests => MaintenanceRequest {
    id: Uuid, ticket_number: String, property_id: Uuid, unit_id: Uuid, tenant_id: Option<Uuid>,
    requested_by: Uuid, category: String, priority: String, title: String, description: String,
    status: String, confirmed_at: Option<DateTime<Utc>>, confirmation_note: Option<String>,
    version: i32, created_at: DateTime<Utc>,
});

model!(work_orders => WorkOrder {
    id: Uuid, order_number: String, request_id: Uuid, property_id: Uuid,
    technician_id: Option<Uuid>, vendor_id: Option<Uuid>, status: String,
    instructions: Option<String>, scheduled_for: Option<NaiveDate>,
    estimated_cost: Option<Decimal>, actual_cost: Option<Decimal>,
    started_at: Option<DateTime<Utc>>, completed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
});

model!(maintenance_updates => MaintenanceUpdate {
    id: Uuid, request_id: Uuid, actor_id: Uuid, from_status: Option<String>, to_status: String,
    note: Option<String>, created_at: DateTime<Utc>,
});

model!(vendor_costs => VendorCost {
    id: Uuid, vendor_id: Uuid, property_id: Uuid, work_order_id: Option<Uuid>, description: String,
    amount: Decimal, incurred_on: NaiveDate,
});

model!(inspections => Inspection {
    id: Uuid, property_id: Uuid, unit_id: Uuid, lease_id: Option<Uuid>, inspection_type: String,
    scheduled_date: NaiveDate, status: String, inspector_id: Option<Uuid>,
    overall_condition: Option<String>, notes: Option<String>, completed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
});

model!(inspection_items => InspectionItem {
    id: Uuid, inspection_id: Uuid, area: String, item: String, condition: Option<String>,
    notes: Option<String>,
});

model!(damage_reports => DamageReport {
    id: Uuid, inspection_id: Uuid, property_id: Uuid, description: String, severity: String,
    estimated_cost: Decimal, status: String, created_at: DateTime<Utc>,
});

model!(notifications => Notification {
    id: Uuid, user_id: Uuid, kind: String, title: String, body: String,
    entity_type: Option<String>, entity_id: Option<Uuid>, dedupe_key: String,
    read_at: Option<DateTime<Utc>>, created_at: DateTime<Utc>,
});

model!(audit_logs => AuditLog {
    id: Uuid, actor_id: Option<Uuid>, action: String, entity_type: String, entity_id: Option<Uuid>,
    property_id: Option<Uuid>, detail: serde_json::Value, created_at: DateTime<Utc>,
});
