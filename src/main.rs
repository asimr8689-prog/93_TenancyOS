use std::time::Duration;

use actix_web::{middleware::Compat, web, App, HttpServer};
use tenancyos::{
    app::{self, AppState},
    config::Config,
    db, handlers, middleware, seed,
};
use tracing_actix_web::TracingLogger;
use tracing_subscriber::EnvFilter;

fn init_logging(json: bool) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if json {
        builder.json().init();
    } else {
        builder.init();
    }
}

#[actix_web::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    if command == "openapi" {
        println!("{}", app::openapi().to_pretty_json()?);
        return Ok(());
    }

    let config = Config::from_env()?;
    init_logging(config.log_json);
    let pool = db::pool(&config.database_url, config.db_pool_size)?;
    db::migrate(&pool)?;

    match command.as_str() {
        "migrate" => {
            tracing::info!("migrations applied");
            return Ok(());
        }
        "seed" => {
            seed::run(&mut *pool.get()?, &config)?;
            return Ok(());
        }
        "serve" => {}
        other => return Err(format!("unknown command '{other}' (serve, migrate, seed, openapi)").into()),
    }

    if config.job_interval_minutes > 0 {
        let pool = pool.clone();
        let every = Duration::from_secs(config.job_interval_minutes * 60);
        actix_web::rt::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            loop {
                ticker.tick().await;
                match db::run(&pool, handlers::system::run_all_jobs).await {
                    Ok(r) => tracing::info!(
                        expired = r.leases_expired,
                        notified = r.notifications_created,
                        "scheduled job finished"
                    ),
                    Err(e) => tracing::error!(error = ?e, "scheduled job failed"),
                }
            }
        });
    }

    let state = web::Data::new(AppState { pool, config: config.clone() });
    tracing::info!(address = %config.bind_addr, env = %config.app_env, "listening");
    let origins = config.cors_origins.clone();
    // Actix drains in-flight requests on Ctrl-C / SIGTERM before exiting.
    HttpServer::new(move || {
        App::new()
            .wrap(middleware::security_headers())
            .wrap(middleware::cors(&origins))
            .wrap(Compat::new(TracingLogger::default()))
            .configure(app::configure(state.clone()))
    })
    .bind(&config.bind_addr)?
    .shutdown_timeout(30)
    .run()
    .await?;
    tracing::info!("shut down cleanly");
    Ok(())
}
