use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::errors::{AppError, AppResult};

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    #[default]
    Asc,
    Desc,
}

/// Query string shared by list and report endpoints. Each endpoint applies only the
/// filters listed in its description.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListParams {
    /// 1-based page number (default 1).
    pub page: Option<i64>,
    /// Page size, 1-100 (default 20).
    pub per_page: Option<i64>,
    /// Sort field; allowed values depend on the endpoint.
    pub sort: Option<String>,
    #[param(inline)]
    pub order: Option<Order>,
    /// Case-insensitive text search.
    pub q: Option<String>,
    pub status: Option<String>,
    pub property_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub tenant_id: Option<Uuid>,
    pub lease_id: Option<Uuid>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub role: Option<String>,
    pub entity_type: Option<String>,
    /// Start of a date range (inclusive).
    pub from: Option<NaiveDate>,
    /// End of a date range (inclusive).
    pub to: Option<NaiveDate>,
}

impl ListParams {
    pub fn page(&self) -> i64 {
        self.page.unwrap_or(1).clamp(1, 1_000_000)
    }
    pub fn per_page(&self) -> i64 {
        self.per_page.unwrap_or(20).clamp(1, 100)
    }
    pub fn offset(&self) -> i64 {
        (self.page() - 1) * self.per_page()
    }
    pub fn sort_key<'a>(&'a self, default: &'a str) -> &'a str {
        self.sort.as_deref().unwrap_or(default)
    }
    pub fn desc(&self, default: Order) -> bool {
        self.order.unwrap_or(default) == Order::Desc
    }
    /// `%term%` with LIKE wildcards in the user's input escaped.
    pub fn like(&self) -> Option<String> {
        self.q.as_ref().filter(|q| !q.trim().is_empty()).map(|q| {
            let escaped = q.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            format!("%{escaped}%")
        })
    }
    pub fn bad_sort(&self) -> AppError {
        AppError::BadRequest(format!("Unsupported sort field '{}'", self.sort.as_deref().unwrap_or("")))
    }
    pub fn check_range(&self) -> AppResult<()> {
        match (self.from, self.to) {
            (Some(a), Some(b)) if a > b => Err(AppError::BadRequest("'from' must not be after 'to'".into())),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub page: i64,
    pub per_page: i64,
    pub total: i64,
}

impl<T> Page<T> {
    pub fn new(data: Vec<T>, total: i64, p: &ListParams) -> Self {
        Self { data, total, page: p.page(), per_page: p.per_page() }
    }
}
