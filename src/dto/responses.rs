use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::{Permission, Role};
use crate::models::*;

#[derive(Serialize, ToSchema)]
pub struct AuthResponse {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub user: User,
}

#[derive(Serialize, ToSchema)]
pub struct Me {
    pub user: User,
    pub permissions: Vec<Permission>,
    /// Linked tenant profile, for tenant accounts.
    pub tenant_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct RoleInfo {
    pub role: Role,
    pub permissions: Vec<Permission>,
}

#[derive(Serialize, ToSchema)]
pub struct Message {
    pub message: String,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyDetail {
    #[serde(flatten)]
    pub property: Property,
    pub buildings: Vec<Building>,
    pub amenities: Vec<Amenity>,
    pub unit_count: i64,
}

#[derive(Serialize, ToSchema)]
pub struct UnitDetail {
    #[serde(flatten)]
    pub unit: Unit,
    pub rooms: Vec<Room>,
    pub amenities: Vec<Amenity>,
}

#[derive(Serialize, ToSchema)]
pub struct TenantDetail {
    #[serde(flatten)]
    pub tenant: Tenant,
    pub properties: Vec<TenantProperty>,
}

#[derive(Serialize, ToSchema)]
pub struct Location {
    pub property_name: String,
    pub address_line: String,
    pub city: String,
    pub unit_number: String,
}

#[derive(Serialize, ToSchema)]
pub struct Technician {
    pub id: Uuid,
    pub full_name: String,
    pub phone: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct WorkOrderList {
    pub request: MaintenanceRequest,
    pub location: Location,
    pub work_orders: Vec<WorkOrder>,
    pub updates: Vec<MaintenanceUpdate>,
}

#[derive(Serialize, ToSchema)]
pub struct InspectionDetail {
    #[serde(flatten)]
    pub inspection: Inspection,
    pub items: Vec<InspectionItem>,
    pub damages: Vec<DamageReport>,
}

#[derive(Serialize, ToSchema)]
pub struct VendorDetail {
    #[serde(flatten)]
    pub vendor: Vendor,
    pub services: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct VendorHistory {
    pub work_orders: Vec<WorkOrder>,
    pub costs: Vec<VendorCost>,
    pub total_cost_by_currency: Vec<Money>,
}

#[derive(Serialize, ToSchema)]
pub struct Money {
    pub currency: String,
    pub amount: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct Balance {
    pub currency: String,
    /// Unpaid amount on invoices due on or before `as_of`.
    pub due_now: Decimal,
    /// Unpaid amount on invoices due strictly before `as_of`.
    pub overdue: Decimal,
    /// Unpaid amount on invoices not yet due.
    pub upcoming: Decimal,
    pub total_paid: Decimal,
    pub as_of: NaiveDate,
}

#[derive(Serialize, ToSchema)]
pub struct DepositLedger {
    pub agreed: Decimal,
    pub held: Decimal,
    pub transactions: Vec<DepositTransaction>,
}

#[derive(Serialize, ToSchema)]
pub struct JobResult {
    pub leases_expired: usize,
    pub notifications_created: usize,
}

#[derive(Serialize, ToSchema)]
pub struct LateFeeResult {
    pub created: Vec<Invoice>,
}

#[derive(Serialize, ToSchema)]
pub struct OccupancyRow {
    pub property_id: Uuid,
    pub property_name: String,
    /// Units excluding inactive ones.
    pub total_units: i64,
    pub occupied: i64,
    pub reserved: i64,
    pub maintenance: i64,
    pub available: i64,
    /// Percentage of non-inactive units covered by a lease on the report date.
    pub occupancy_rate: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct OccupancyReport {
    pub as_of: NaiveDate,
    pub totals: OccupancyRow,
    pub properties: Vec<OccupancyRow>,
}

#[derive(Serialize, ToSchema)]
pub struct FinancialSummary {
    pub currency: String,
    pub invoiced: Decimal,
    /// Recorded (not reversed) payments with `paid_on` in the range.
    pub collected: Decimal,
    pub outstanding: Decimal,
    pub overdue: Decimal,
    pub late_fees_invoiced: Decimal,
    pub deposits_held: Decimal,
    pub deposits_refunded: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct IncomeRow {
    pub currency: String,
    /// `YYYY-MM`
    pub month: String,
    pub collected: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct OutstandingRow {
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub lease_id: Uuid,
    pub currency: String,
    pub outstanding: Decimal,
    pub overdue: Decimal,
    pub oldest_due_date: NaiveDate,
}

#[derive(Serialize, ToSchema)]
pub struct ExpiringLease {
    pub lease: Lease,
    pub days_remaining: i64,
}

#[derive(Serialize, ToSchema)]
pub struct MaintenanceCostRow {
    pub property_id: Uuid,
    pub currency: String,
    pub category: String,
    pub work_orders: i64,
    pub estimated: Decimal,
    pub actual: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct PerformanceRow {
    pub property_id: Uuid,
    pub property_name: String,
    pub currency: String,
    pub occupancy_rate: Decimal,
    pub collected: Decimal,
    pub outstanding: Decimal,
    pub maintenance_cost: Decimal,
    /// collected minus maintenance_cost
    pub net: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct Count {
    pub key: String,
    pub count: i64,
}

#[derive(Serialize, ToSchema)]
pub struct TenancyStats {
    pub tenants_total: i64,
    pub tenants_by_verification: Vec<Count>,
    pub leases_by_status: Vec<Count>,
    pub active_leases: i64,
    pub average_term_days: i64,
}
