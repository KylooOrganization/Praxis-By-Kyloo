//! Configuración leída del entorno, una sola vez al arrancar.

use praxis_oidc::Provider;

#[derive(Clone, Debug)]
pub struct Config {
    pub development: bool,
    pub database_url: String,
    pub bind_addr: String,
    pub public_url: String,
    pub admin_emails: Vec<String>,
    pub providers: Vec<Provider>,
    /// La URL pública del MCP: el `aud` de los tokens de acceso de Kyloo y el recurso protegido
    /// que se anuncia en `/.well-known/oauth-protected-resource`.
    pub mcp_resource: String,
    pub resend_api_key: Option<String>,
    pub email_from: String,
}

fn env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let development = env("APP_ENV").as_deref() != Some("production");
        let mut providers = Vec::new();
        if let (Some(issuer), Some(client_id)) = (env("KYLOO_ISSUER"), env("KYLOO_CLIENT_ID")) {
            providers.push(Provider {
                name: "kyloo".into(),
                issuer,
                client_id,
                client_secret: env("KYLOO_CLIENT_SECRET"),
                scopes: vec!["openid".into(), "profile".into(), "email".into()],
            });
        }
        if let (Some(client_id), Some(secret)) =
            (env("GOOGLE_CLIENT_ID"), env("GOOGLE_CLIENT_SECRET"))
        {
            providers.push(Provider {
                name: "google".into(),
                issuer: "https://accounts.google.com".into(),
                client_id,
                client_secret: Some(secret),
                scopes: vec!["openid".into(), "profile".into(), "email".into()],
            });
        }
        let public_url = env("PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".into());
        Ok(Self {
            development,
            database_url: env("DATABASE_URL")
                .ok_or_else(|| anyhow::anyhow!("DATABASE_URL is required"))?,
            bind_addr: env("BIND_ADDR").unwrap_or_else(|| "127.0.0.1:8080".into()),
            mcp_resource: env("MCP_RESOURCE")
                .unwrap_or_else(|| format!("{}/api/mcp", public_url.trim_end_matches('/'))),
            public_url,
            admin_emails: env("ADMIN_EMAILS")
                .map(|v| v.split(',').map(|e| e.trim().to_lowercase()).collect())
                .unwrap_or_default(),
            providers,
            resend_api_key: env("RESEND_API_KEY"),
            email_from: env("EMAIL_FROM").unwrap_or_else(|| "Praxis <noreply@localhost>".into()),
        })
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
