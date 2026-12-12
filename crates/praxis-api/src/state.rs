use std::{
    collections::HashMap,
    ops::Deref,
    sync::{Arc, Mutex},
};

use uuid::Uuid;

use praxis_oidc::OidcClient;
use sqlx::PgPool;

use crate::{config::Config, events::Events};

pub struct Inner {
    pub db: PgPool,
    pub config: Config,
    pub events: Events,
    pub oidc: HashMap<String, OidcClient>,
    /// El SDK de Kyloo Accounts. `None` si no hay `KYLOO_ISSUER`/`KYLOO_CLIENT_ID`: sin Kyloo no hay
    /// OAuth del MCP, pero los tokens personales siguen funcionando.
    pub kyloo: Option<kyloo_auth::Kyloo>,
    pub http: reqwest::Client,
    /// Conexiones SSE abiertas por persona: es lo que define «en línea».
    pub presence: Mutex<HashMap<Uuid, usize>>,
    /// El router completo, para que el MCP llame a la API por dentro y herede sus permisos.
    pub router: std::sync::OnceLock<axum::Router>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}
