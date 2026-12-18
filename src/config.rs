use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_ttl_minutes: i64,
    pub bind_addr: String,
    pub app_env: String,
    pub cors_origins: Vec<String>,
    pub db_pool_size: u32,
    /// Interval of the background expiry/reminder job; 0 disables it.
    pub job_interval_minutes: u64,
    pub log_json: bool,
}

fn var(name: &str, default: &str) -> String {
    env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

fn number<T: std::str::FromStr>(name: &str, default: &str) -> Result<T, String> {
    var(name, default).parse().map_err(|_| format!("{name} must be a number"))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required")?;
        let jwt_secret = env::var("JWT_SECRET").map_err(|_| "JWT_SECRET is required")?;
        if jwt_secret.len() < 32 || jwt_secret.starts_with("change-me") {
            return Err("JWT_SECRET must be a random value of at least 32 characters".into());
        }
        Ok(Self {
            database_url,
            jwt_secret,
            jwt_ttl_minutes: number("JWT_TTL_MINUTES", "480")?,
            bind_addr: var("BIND_ADDR", "127.0.0.1:8080"),
            app_env: var("APP_ENV", "development"),
            cors_origins: var("CORS_ALLOWED_ORIGINS", "http://localhost:5173")
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            db_pool_size: number("DB_POOL_SIZE", "10")?,
            job_interval_minutes: number("JOB_INTERVAL_MINUTES", "60")?,
            log_json: var("LOG_FORMAT", "text") == "json",
        })
    }
}
