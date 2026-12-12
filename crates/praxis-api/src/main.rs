mod access;
mod auth;
mod config;
mod error;
mod events;
mod mailer;
mod modules;
mod routes;
mod state;
mod util;

use std::{collections::HashMap, sync::Arc, time::Duration};

use praxis_oidc::OidcClient;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use crate::{
    config::Config,
    events::Events,
    state::{AppState, Inner},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = Config::from_env()?;
    // Pool pequeño a propósito: cada conexión de Postgres cuesta ~10 MB en el servidor.
    let db = PgPoolOptions::new()
        .max_connections(8)
        .min_connections(0)
        .idle_timeout(Duration::from_secs(30))
        .acquire_timeout(Duration::from_secs(10))
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    let oidc: HashMap<String, OidcClient> = config
        .providers
        .iter()
        .map(|p| (p.name.clone(), OidcClient::new(p.clone())))
        .collect();

    let kyloo = config
        .providers
        .iter()
        .find(|p| p.name == "kyloo")
        .map(|p| {
            let mut options = kyloo_auth::KylooOptions::new(&p.issuer, &p.client_id);
            options.client_secret = p.client_secret.clone();
            options.resource = Some(config.mcp_resource.clone());
            kyloo_auth::Kyloo::new(options)
        })
        .transpose()?;

    let state = AppState(Arc::new(Inner {
        db,
        events: Events::new(),
        oidc,
        kyloo,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()?,
        config: config.clone(),
        presence: Default::default(),
        router: Default::default(),
    }));

    let app = routes::build(state.clone());
    let _ = state.router.set(app.clone());
    let listener = TcpListener::bind(&config.bind_addr).await?;
    tracing::info!("praxis listening on http://{}", config.bind_addr);
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
