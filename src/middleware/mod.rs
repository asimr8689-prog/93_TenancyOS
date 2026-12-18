//! Request extractors and HTTP-level policy.
use std::{future::Future, pin::Pin};

use actix_cors::Cors;
use actix_web::{
    dev::Payload,
    http::{header, Method},
    middleware::DefaultHeaders,
    web, FromRequest, HttpRequest,
};
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::errors::AppError;

/// JSON body that has passed validation.
pub struct ValidJson<T>(pub T);

impl<T: DeserializeOwned + Validate + 'static> FromRequest for ValidJson<T> {
    type Error = actix_web::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>>>>;

    fn from_request(req: &HttpRequest, payload: &mut Payload) -> Self::Future {
        let json = web::Json::<T>::from_request(req, payload);
        Box::pin(async move {
            let value = json.await?.into_inner();
            value.validate().map_err(AppError::from)?;
            Ok(ValidJson(value))
        })
    }
}

/// The `Idempotency-Key` header required on payment requests.
pub struct IdempotencyKey(pub String);

impl FromRequest for IdempotencyKey {
    type Error = AppError;
    type Future = std::future::Ready<Result<Self, AppError>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let key = req
            .headers()
            .get("Idempotency-Key")
            .and_then(|v| v.to_str().ok())
            .filter(|v| (8..=100).contains(&v.len()) && v.chars().all(|c| c.is_ascii_graphic()));
        std::future::ready(
            key.map(|k| IdempotencyKey(k.to_string())).ok_or_else(|| {
                AppError::BadRequest("An Idempotency-Key header of 8-100 characters is required".into())
            }),
        )
    }
}

/// Makes extractor failures use the standard error body.
pub fn extractor_config(cfg: &mut web::ServiceConfig) {
    cfg.app_data(
        web::JsonConfig::default()
            .limit(64 * 1024)
            .error_handler(|e, _| AppError::BadRequest(format!("Invalid JSON body: {e}")).into()),
    )
    .app_data(
        web::QueryConfig::default()
            .error_handler(|e, _| AppError::BadRequest(format!("Invalid query string: {e}")).into()),
    )
    .app_data(web::PathConfig::default().error_handler(|_, _| AppError::NotFound("Resource").into()));
}

pub fn security_headers() -> DefaultHeaders {
    DefaultHeaders::new()
        .add((header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .add((header::X_FRAME_OPTIONS, "DENY"))
        .add((header::CACHE_CONTROL, "no-store"))
        .add((header::REFERRER_POLICY, "no-referrer"))
}

pub fn cors(origins: &[String]) -> Cors {
    let mut cors = Cors::default()
        .allowed_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allowed_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::HeaderName::from_static("idempotency-key"),
        ])
        .max_age(3600);
    for origin in origins {
        cors = cors.allowed_origin(origin);
    }
    cors
}
