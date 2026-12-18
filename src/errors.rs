use actix_web::{http::StatusCode, HttpResponse, ResponseError};
use diesel::result::{DatabaseErrorKind, Error as DieselError};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("You do not have permission to perform this action")]
    Forbidden,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unprocessable(String),
    #[error("Request validation failed")]
    Validation(serde_json::Value),
    #[error("Internal server error")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

/// Shape of every error response.
#[derive(Serialize, ToSchema)]
pub struct ErrorResponse {
    pub error: ErrorBody,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl ResponseError for AppError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Unprocessable(_) | Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let code = match self {
            Self::BadRequest(_) => "bad_request",
            Self::Unauthorized(_) => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Unprocessable(_) => "unprocessable",
            Self::Validation(_) => "validation_failed",
            Self::Internal(cause) => {
                tracing::error!(%cause, "internal error");
                "internal_error"
            }
        };
        let details = match self {
            Self::Validation(v) => Some(v.clone()),
            _ => None,
        };
        HttpResponse::build(self.status_code())
            .json(ErrorResponse { error: ErrorBody { code: code.into(), message: self.to_string(), details } })
    }
}

fn constraint_message(name: &str) -> Option<&'static str> {
    Some(match name {
        "users_email_key" => "A user with this email already exists",
        "properties_code_key" => "A property with this code already exists",
        "property_assignments_active_uq" => "This user already holds that assignment on the property",
        "buildings_property_id_name_key" => "A building with this name already exists on the property",
        "units_property_id_unit_number_key" => "This unit number already exists on the property",
        "rooms_unit_id_name_key" => "A room with this name already exists in the unit",
        "amenities_name_key" => "This amenity already exists",
        "tenants_user_id_key" => "This user account is already linked to a tenant",
        "leases_no_overlap" => "The unit already has a lease covering part of these dates",
        "leases_renewed_from_key" => "This lease has already been renewed",
        "invoices_rent_period_uq" => "Rent for this period has already been invoiced",
        "invoices_late_fee_uq" => "A late fee already exists for this invoice",
        "payments_reference_uq" => "A payment with this method and reference is already recorded",
        "payments_recorded_by_idempotency_key_key" => "This Idempotency-Key was already used",
        "deposit_reference_uq" => "A deposit transaction with this reference already exists",
        "deposit_damage_uq" => "This damage report has already been charged",
        "vendors_name_key" => "A vendor with this name already exists",
        "work_orders_one_open_uq" => "The request already has an open work order",
        "inspection_items_inspection_id_area_item_key" => "Duplicate checklist item",
        _ => return None,
    })
}

impl From<DieselError> for AppError {
    fn from(e: DieselError) -> Self {
        match e {
            DieselError::NotFound => Self::NotFound("Resource"),
            DieselError::DatabaseError(kind, info) => {
                if let Some(msg) = info.constraint_name().and_then(constraint_message) {
                    return Self::Conflict(msg.into());
                }
                match kind {
                    DatabaseErrorKind::UniqueViolation => Self::Conflict("Duplicate record".into()),
                    DatabaseErrorKind::ForeignKeyViolation => {
                        Self::Unprocessable("A referenced record does not exist or is in use".into())
                    }
                    DatabaseErrorKind::CheckViolation => {
                        Self::Unprocessable("The data violates a database rule".into())
                    }
                    DatabaseErrorKind::SerializationFailure => Self::Conflict("Concurrent update, please retry".into()),
                    _ if info.message().contains("deadlock detected") => {
                        Self::Conflict("Concurrent update, please retry".into())
                    }
                    _ => Self::Internal(info.message().to_string()),
                }
            }
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<validator::ValidationErrors> for AppError {
    fn from(e: validator::ValidationErrors) -> Self {
        Self::Validation(serde_json::to_value(e).unwrap_or_default())
    }
}
