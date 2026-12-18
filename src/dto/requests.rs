use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;
use validator::{Validate, ValidationError};

use crate::auth::Role;

macro_rules! str_enum {
    ($name:ident { $($variant:ident => $s:literal,)* }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        pub enum $name { $(#[serde(rename = $s)] $variant,)* }
        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $s,)* }
            }
        }
    };
}

str_enum!(UserStatus { Active => "active", Suspended => "suspended", Deactivated => "deactivated", });
str_enum!(PropertyType { Residential => "residential", Commercial => "commercial", MixedUse => "mixed_use", Industrial => "industrial", });
str_enum!(PropertyStatus { Active => "active", UnderRenovation => "under_renovation", Inactive => "inactive", });
str_enum!(Relationship { Owner => "owner", Manager => "manager", Finance => "finance", Maintenance => "maintenance", Auditor => "auditor", });
str_enum!(UnitType { Apartment => "apartment", House => "house", Studio => "studio", Office => "office", Retail => "retail", Warehouse => "warehouse", Parking => "parking", Room => "room", });
// Occupied and reserved are derived from leases and cannot be set by hand.
str_enum!(ManualUnitStatus { Available => "available", Maintenance => "maintenance", Inactive => "inactive", });
str_enum!(Verification { Unverified => "unverified", Pending => "pending", Verified => "verified", Rejected => "rejected", });
str_enum!(Frequency { Monthly => "monthly", Quarterly => "quarterly", Semiannual => "semiannual", Annual => "annual", });
str_enum!(LateFeeType { None => "none", Flat => "flat", Percent => "percent", });
str_enum!(ChargeKind { Damage => "damage", Other => "other", });
str_enum!(PaymentMethod { Cash => "cash", BankTransfer => "bank_transfer", Cheque => "cheque", CardSimulated => "card_simulated", OnlineSimulated => "online_simulated", });
str_enum!(SimulatedOutcome { Success => "success", Decline => "decline", });
str_enum!(DepositKind { Received => "received", Deduction => "deduction", Refund => "refund", });
str_enum!(Category { Plumbing => "plumbing", Electrical => "electrical", Hvac => "hvac", Appliance => "appliance", Structural => "structural", Pest => "pest", Cleaning => "cleaning", Security => "security", Other => "other", });
str_enum!(Priority { Low => "low", Medium => "medium", High => "high", Emergency => "emergency", });
str_enum!(WorkAction { Start => "start", Hold => "hold", Resume => "resume", Complete => "complete", Cancel => "cancel", });
str_enum!(CloseAction { Cancel => "cancel", Reject => "reject", });
str_enum!(InspectionType { MoveIn => "move_in", MoveOut => "move_out", Routine => "routine", });
str_enum!(Condition { Excellent => "excellent", Good => "good", Fair => "fair", Poor => "poor", Damaged => "damaged", Missing => "missing", });
str_enum!(Severity { Minor => "minor", Moderate => "moderate", Major => "major", });
str_enum!(DamageResolution { Waived => "waived", Resolved => "resolved", });
str_enum!(ActiveStatus { Active => "active", Inactive => "inactive", });

const MAX_MONEY: i64 = 1_000_000_000;

fn money_ok(v: &Decimal, allow_zero: bool) -> Result<(), ValidationError> {
    let in_range = *v <= Decimal::from(MAX_MONEY)
        && if allow_zero { !v.is_sign_negative() || v.is_zero() } else { *v > Decimal::ZERO };
    if in_range && v.normalize().scale() <= 2 {
        Ok(())
    } else {
        Err(ValidationError::new("amount").with_message(
            if allow_zero {
                "must be between 0 and 1000000000 with at most 2 decimals"
            } else {
                "must be greater than 0, at most 1000000000, with at most 2 decimals"
            }
            .into(),
        ))
    }
}
fn positive(v: &Decimal) -> Result<(), ValidationError> {
    money_ok(v, false)
}
fn non_negative(v: &Decimal) -> Result<(), ValidationError> {
    money_ok(v, true)
}
fn not_blank(v: &str) -> Result<(), ValidationError> {
    if v.trim().is_empty() {
        Err(ValidationError::new("blank").with_message("must not be blank".into()))
    } else {
        Ok(())
    }
}
fn strong_password(v: &str) -> Result<(), ValidationError> {
    if v.len() >= 10 && v.len() <= 128 && v.chars().any(|c| c.is_ascii_digit()) && v.chars().any(char::is_alphabetic) {
        Ok(())
    } else {
        Err(ValidationError::new("password").with_message("must be 10-128 characters with letters and digits".into()))
    }
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Register {
    #[validate(email, length(max = 254))]
    pub email: String,
    #[validate(custom(function = strong_password))]
    pub password: String,
    #[validate(length(max = 120), custom(function = not_blank))]
    pub full_name: String,
    #[validate(length(max = 30))]
    pub phone: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Login {
    #[validate(length(min = 1, max = 254))]
    pub email: String,
    #[validate(length(min = 1, max = 128))]
    pub password: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProfile {
    #[validate(length(max = 120), custom(function = not_blank))]
    pub full_name: String,
    #[validate(length(max = 30))]
    pub phone: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    pub current_password: String,
    #[validate(custom(function = strong_password))]
    pub new_password: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateUser {
    #[validate(email, length(max = 254))]
    pub email: String,
    #[validate(custom(function = strong_password))]
    pub password: String,
    #[validate(length(max = 120), custom(function = not_blank))]
    pub full_name: String,
    #[validate(length(max = 30))]
    pub phone: Option<String>,
    pub role: Role,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateUser {
    pub role: Option<Role>,
    pub status: Option<UserStatus>,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PropertyInput {
    #[validate(length(min = 2, max = 20), custom(function = not_blank))]
    pub code: String,
    #[validate(length(max = 120), custom(function = not_blank))]
    pub name: String,
    pub property_type: PropertyType,
    #[validate(length(max = 200), custom(function = not_blank))]
    pub address_line: String,
    #[validate(length(max = 80), custom(function = not_blank))]
    pub city: String,
    #[validate(length(max = 80))]
    pub region: Option<String>,
    #[validate(length(max = 20))]
    pub postal_code: Option<String>,
    #[validate(length(max = 80), custom(function = not_blank))]
    pub country: String,
    #[validate(length(max = 2000))]
    pub description: Option<String>,
    #[validate(length(equal = 3))]
    pub currency: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProperty {
    #[validate(length(max = 120), custom(function = not_blank))]
    pub name: String,
    #[validate(length(max = 2000))]
    pub description: Option<String>,
    pub status: PropertyStatus,
    /// Version last read by the client; a stale value is rejected with 409.
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAssignment {
    pub user_id: Uuid,
    pub relationship: Relationship,
    #[validate(custom(function = positive))]
    pub ownership_percent: Option<Decimal>,
    pub start_date: Option<NaiveDate>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBuilding {
    #[validate(length(max = 80), custom(function = not_blank))]
    pub name: String,
    #[validate(range(min = 1, max = 200))]
    pub floors: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UnitInput {
    pub building_id: Option<Uuid>,
    #[validate(length(max = 20), custom(function = not_blank))]
    pub unit_number: String,
    pub unit_type: UnitType,
    #[validate(range(min = 0, max = 50))]
    pub bedrooms: i32,
    #[validate(range(min = 0, max = 50))]
    pub bathrooms: i32,
    #[validate(custom(function = positive))]
    pub area_sqm: Option<Decimal>,
    #[validate(custom(function = non_negative))]
    pub market_rent: Decimal,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateUnit {
    #[validate(custom(function = non_negative))]
    pub market_rent: Decimal,
    pub status: Option<ManualUnitStatus>,
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRoom {
    #[validate(length(max = 60), custom(function = not_blank))]
    pub name: String,
    #[validate(length(max = 40), custom(function = not_blank))]
    pub room_type: String,
    #[validate(custom(function = positive))]
    pub area_sqm: Option<Decimal>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAmenity {
    #[validate(length(max = 60), custom(function = not_blank))]
    pub name: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetAmenities {
    #[validate(length(max = 50))]
    pub amenity_ids: Vec<Uuid>,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTenant {
    /// Property the tenant is applying to; determines who can see the record.
    pub property_id: Uuid,
    #[validate(length(max = 120), custom(function = not_blank))]
    pub full_name: String,
    #[validate(email, length(max = 254))]
    pub email: String,
    #[validate(length(min = 5, max = 30))]
    pub phone: String,
    #[validate(length(max = 120))]
    pub emergency_name: Option<String>,
    #[validate(length(max = 30))]
    pub emergency_phone: Option<String>,
    #[validate(length(max = 60))]
    pub emergency_relation: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTenant {
    #[validate(length(max = 120), custom(function = not_blank))]
    pub full_name: String,
    #[validate(email, length(max = 254))]
    pub email: String,
    #[validate(length(min = 5, max = 30))]
    pub phone: String,
    #[validate(length(max = 120))]
    pub emergency_name: Option<String>,
    #[validate(length(max = 30))]
    pub emergency_phone: Option<String>,
    #[validate(length(max = 60))]
    pub emergency_relation: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyTenant {
    pub status: Verification,
    #[validate(length(max = 500))]
    pub note: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkAccount {
    #[validate(email)]
    pub email: String,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LeaseInput {
    pub unit_id: Uuid,
    pub tenant_id: Uuid,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    #[validate(custom(function = positive))]
    pub rent_amount: Decimal,
    pub payment_frequency: Frequency,
    #[validate(custom(function = non_negative))]
    pub security_deposit: Decimal,
    pub late_fee_type: LateFeeType,
    #[validate(custom(function = non_negative))]
    pub late_fee_value: Decimal,
    #[validate(range(min = 0, max = 60))]
    pub grace_days: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RenewLease {
    pub end_date: NaiveDate,
    #[validate(custom(function = positive))]
    pub rent_amount: Option<Decimal>,
    #[validate(custom(function = non_negative))]
    pub security_deposit: Option<Decimal>,
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TerminateLease {
    pub terminated_on: NaiveDate,
    #[validate(length(max = 500), custom(function = not_blank))]
    pub reason: String,
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VersionOnly {
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDocument {
    #[validate(length(max = 40), custom(function = not_blank))]
    pub document_type: String,
    #[validate(length(max = 200), custom(function = not_blank))]
    pub filename: String,
    #[validate(length(max = 100), custom(function = not_blank))]
    pub content_type: String,
    #[validate(range(min = 1, max = 104857600))]
    pub size_bytes: i64,
    /// Opaque pointer to externally stored content; the API stores metadata only.
    #[validate(length(max = 300), custom(function = not_blank))]
    pub storage_reference: String,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCharge {
    pub lease_id: Uuid,
    pub kind: ChargeKind,
    #[validate(length(max = 200), custom(function = not_blank))]
    pub description: String,
    #[validate(custom(function = positive))]
    pub amount: Decimal,
    pub due_date: NaiveDate,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordPayment {
    pub invoice_id: Uuid,
    #[validate(custom(function = positive))]
    pub amount: Decimal,
    pub method: PaymentMethod,
    #[validate(length(max = 80), custom(function = not_blank))]
    pub reference: Option<String>,
    pub paid_on: Option<NaiveDate>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SimulatePayment {
    pub invoice_id: Uuid,
    #[validate(custom(function = positive))]
    pub amount: Decimal,
    pub outcome: SimulatedOutcome,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Reason {
    #[validate(length(max = 500), custom(function = not_blank))]
    pub reason: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDepositTransaction {
    pub kind: DepositKind,
    #[validate(custom(function = positive))]
    pub amount: Decimal,
    #[validate(length(max = 500), custom(function = not_blank))]
    pub reason: String,
    #[validate(length(max = 80), custom(function = not_blank))]
    pub reference: Option<String>,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateMaintenance {
    pub unit_id: Uuid,
    pub category: Category,
    pub priority: Priority,
    #[validate(length(max = 120), custom(function = not_blank))]
    pub title: String,
    #[validate(length(max = 2000), custom(function = not_blank))]
    pub description: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Triage {
    pub category: Category,
    pub priority: Priority,
    pub version: i32,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseRequest {
    pub action: CloseAction,
    #[validate(length(max = 500), custom(function = not_blank))]
    pub reason: String,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateWorkOrder {
    pub technician_id: Option<Uuid>,
    pub vendor_id: Option<Uuid>,
    #[validate(length(max = 1000))]
    pub instructions: Option<String>,
    pub scheduled_for: Option<NaiveDate>,
    #[validate(custom(function = non_negative))]
    pub estimated_cost: Option<Decimal>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkOrderStatus {
    pub action: WorkAction,
    #[validate(length(max = 500))]
    pub note: Option<String>,
    /// Required when completing.
    #[validate(custom(function = non_negative))]
    pub actual_cost: Option<Decimal>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmCompletion {
    /// `false` reopens the request for further work.
    pub satisfied: bool,
    #[validate(length(max = 500))]
    pub note: Option<String>,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VendorInput {
    #[validate(length(max = 120), custom(function = not_blank))]
    pub name: String,
    #[validate(length(max = 120))]
    pub contact_name: Option<String>,
    #[validate(email)]
    pub email: Option<String>,
    #[validate(length(min = 5, max = 30))]
    pub phone: String,
    pub status: Option<ActiveStatus>,
    #[validate(length(min = 1, max = 9))]
    pub services: Vec<Category>,
}

/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInspection {
    pub unit_id: Uuid,
    pub lease_id: Option<Uuid>,
    pub inspection_type: InspectionType,
    pub scheduled_date: NaiveDate,
    pub inspector_id: Option<Uuid>,
}
#[derive(Debug, Serialize, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChecklistEntry {
    #[validate(length(max = 60), custom(function = not_blank))]
    pub area: String,
    #[validate(length(max = 80), custom(function = not_blank))]
    pub item: String,
    pub condition: Condition,
    #[validate(length(max = 500))]
    pub notes: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordItems {
    #[validate(length(min = 1, max = 100), nested)]
    pub items: Vec<ChecklistEntry>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompleteInspection {
    pub overall_condition: Condition,
    #[validate(length(max = 2000))]
    pub notes: Option<String>,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDamage {
    #[validate(length(max = 1000), custom(function = not_blank))]
    pub description: String,
    pub severity: Severity,
    #[validate(custom(function = non_negative))]
    pub estimated_cost: Decimal,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveDamage {
    pub status: DamageResolution,
}
/// JSON request body.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChargeDamage {
    #[validate(custom(function = positive))]
    pub amount: Decimal,
}
