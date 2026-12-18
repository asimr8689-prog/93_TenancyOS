use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::errors::{AppError, AppResult};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    /// Server-side session; revoking it invalidates the token.
    pub sid: Uuid,
    pub exp: i64,
    pub iat: i64,
}

pub fn issue(secret: &str, user: Uuid, session: Uuid, ttl_minutes: i64) -> AppResult<String> {
    let now = Utc::now();
    let claims = Claims {
        sub: user,
        sid: session,
        iat: now.timestamp(),
        exp: (now + Duration::minutes(ttl_minutes)).timestamp(),
    };
    encode(&Header::new(Algorithm::HS256), &claims, &EncodingKey::from_secret(secret.as_bytes()))
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn verify(secret: &str, token: &str) -> AppResult<Claims> {
    decode::<Claims>(token, &DecodingKey::from_secret(secret.as_bytes()), &Validation::new(Algorithm::HS256))
        .map(|d| d.claims)
        .map_err(|_| AppError::Unauthorized("Invalid or expired token".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejection() {
        let secret = "0123456789012345678901234567890123456789";
        let (u, s) = (Uuid::new_v4(), Uuid::new_v4());
        let token = issue(secret, u, s, 5).unwrap();
        let claims = verify(secret, &token).unwrap();
        assert_eq!((claims.sub, claims.sid), (u, s));
        assert!(verify("another-secret-another-secret-another", &token).is_err());
        assert!(verify(secret, &issue(secret, u, s, -5).unwrap()).is_err());
    }
}
