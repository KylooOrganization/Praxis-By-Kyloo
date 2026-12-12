//! Cliente OIDC mínimo y reutilizable.
//!
//! Sirve igual para Kyloo Accounts que para Google: ambos son OIDC estándar, así que
//! la única diferencia es la URL del emisor. El flujo es código de autorización con PKCE.
//!
//! ⚠️ El `id_token` de Kyloo Accounts **no trae el correo**: se pide por `userinfo`.
//! Por eso `identity()` combina las dos fuentes y exige `email_verified` para dar por bueno
//! un correo.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::RwLock;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid id_token: {0}")]
    Token(String),
    #[error("provider misconfigured: {0}")]
    Config(String),
}

/// Configuración de un proveedor, tal como llega de las variables de entorno.
#[derive(Clone, Debug)]
pub struct Provider {
    /// Nombre corto estable (`kyloo`, `google`). Es la primera mitad de la clave de identidad.
    pub name: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Discovery {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub userinfo_endpoint: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub id_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IdClaims {
    sub: String,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<bool>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserInfo {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<bool>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    picture: Option<String>,
}

/// Lo que Praxis necesita saber de quien acaba de entrar.
#[derive(Clone, Debug)]
pub struct Identity {
    pub provider: String,
    pub subject: String,
    pub email: String,
    pub email_verified: bool,
    pub name: Option<String>,
    pub picture: Option<String>,
}

/// Par PKCE: `(code_verifier, code_challenge)`.
pub fn pkce_pair() -> (String, String) {
    let verifier = random_token(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// Cadena aleatoria URL-safe con `bytes` bytes de entropía.
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

struct Cache {
    discovery: Option<(Discovery, Instant)>,
    jwks: Option<(JwkSet, Instant)>,
}

#[derive(Clone)]
pub struct OidcClient {
    http: reqwest::Client,
    pub provider: Provider,
    cache: Arc<RwLock<Cache>>,
}

const CACHE_TTL: Duration = Duration::from_secs(3600);

impl OidcClient {
    pub fn new(provider: Provider) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("reqwest client");
        Self {
            http,
            provider,
            cache: Arc::new(RwLock::new(Cache {
                discovery: None,
                jwks: None,
            })),
        }
    }

    async fn discovery(&self) -> Result<Discovery, AuthError> {
        if let Some((d, at)) = &self.cache.read().await.discovery {
            if at.elapsed() < CACHE_TTL {
                return Ok(d.clone());
            }
        }
        let url = format!(
            "{}/.well-known/openid-configuration",
            self.provider.issuer.trim_end_matches('/')
        );
        let d: Discovery = self
            .http
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.cache.write().await.discovery = Some((d.clone(), Instant::now()));
        Ok(d)
    }

    async fn jwks(&self, force: bool) -> Result<JwkSet, AuthError> {
        if !force {
            if let Some((j, at)) = &self.cache.read().await.jwks {
                if at.elapsed() < CACHE_TTL {
                    return Ok(j.clone());
                }
            }
        }
        let d = self.discovery().await?;
        let j: JwkSet = self
            .http
            .get(d.jwks_uri)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.cache.write().await.jwks = Some((j.clone(), Instant::now()));
        Ok(j)
    }

    /// URL a la que se redirige al navegador para empezar el flujo.
    pub async fn authorization_url(
        &self,
        redirect_uri: &str,
        state: &str,
        nonce: &str,
        code_challenge: &str,
    ) -> Result<String, AuthError> {
        let d = self.discovery().await?;
        let mut url = reqwest::Url::parse(&d.authorization_endpoint)
            .map_err(|e| AuthError::Config(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.provider.client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("scope", &self.provider.scopes.join(" "))
            .append_pair("state", state)
            .append_pair("nonce", nonce)
            .append_pair("code_challenge", code_challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(url.to_string())
    }

    pub async fn exchange_code(
        &self,
        code: &str,
        redirect_uri: &str,
        code_verifier: &str,
    ) -> Result<TokenResponse, AuthError> {
        let d = self.discovery().await?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", self.provider.client_id.as_str()),
            ("code_verifier", code_verifier),
        ];
        let mut request = self.http.post(d.token_endpoint).form(&form);
        // `client_secret_basic`: es como se registra un cliente en Kyloo Accounts y Google lo
        // acepta también. Mandar el secreto en el cuerpo (`client_secret_post`) da 400 en Kyloo.
        if let Some(secret) = &self.provider.client_secret {
            request = request.basic_auth(
                urlencoding::encode(&self.provider.client_id),
                Some(urlencoding::encode(secret)),
            );
        }
        Ok(request.send().await?.error_for_status()?.json().await?)
    }

    async fn verify_id_token(&self, id_token: &str, nonce: &str) -> Result<IdClaims, AuthError> {
        let header = decode_header(id_token).map_err(|e| AuthError::Token(e.to_string()))?;
        if !matches!(
            header.alg,
            Algorithm::RS256 | Algorithm::ES256 | Algorithm::EdDSA
        ) {
            return Err(AuthError::Token(format!(
                "unsupported alg {:?}",
                header.alg
            )));
        }
        let kid = header.kid.clone();
        // Si la clave no está, se vuelve a pedir el JWKS una vez: el emisor pudo rotarlas.
        let mut jwks = self.jwks(false).await?;
        let mut jwk = kid.as_deref().and_then(|k| jwks.find(k)).cloned();
        if jwk.is_none() {
            jwks = self.jwks(true).await?;
            jwk = kid.as_deref().and_then(|k| jwks.find(k)).cloned();
        }
        let jwk = jwk.ok_or_else(|| AuthError::Token("signing key not found".into()))?;
        let key = DecodingKey::from_jwk(&jwk).map_err(|e| AuthError::Token(e.to_string()))?;

        let mut v = Validation::new(header.alg);
        let issuer = self.provider.issuer.trim_end_matches('/').to_string();
        // Google emite el `iss` con y sin esquema según la ruta.
        let bare = issuer.trim_start_matches("https://").to_string();
        v.set_issuer(&[issuer.as_str(), bare.as_str()]);
        v.set_audience(&[self.provider.client_id.as_str()]);
        let claims = decode::<IdClaims>(id_token, &key, &v)
            .map_err(|e| AuthError::Token(e.to_string()))?
            .claims;
        if claims.nonce.as_deref() != Some(nonce) {
            return Err(AuthError::Token("nonce mismatch".into()));
        }
        Ok(claims)
    }

    async fn userinfo(&self, access_token: &str) -> Result<Option<UserInfo>, AuthError> {
        let d = self.discovery().await?;
        let Some(url) = d.userinfo_endpoint else {
            return Ok(None);
        };
        Ok(Some(
            self.http
                .get(url)
                .bearer_auth(access_token)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?,
        ))
    }

    /// Resuelve la identidad completa a partir de la respuesta del endpoint de token.
    pub async fn identity(
        &self,
        tokens: &TokenResponse,
        nonce: &str,
    ) -> Result<Identity, AuthError> {
        let id_token = tokens
            .id_token
            .as_deref()
            .ok_or_else(|| AuthError::Token("missing id_token".into()))?;
        let claims = self.verify_id_token(id_token, nonce).await?;

        let (mut email, mut verified, mut name, mut picture) = (
            claims.email,
            claims.email_verified,
            claims.name,
            claims.picture,
        );
        // El `id_token` puede traer solo parte del perfil (Kyloo omite `picture` ahí): lo que falte
        // se pide a `userinfo`, no solo el correo.
        if email.is_none() || verified.is_none() || picture.is_none() || name.is_none() {
            if let Some(info) = self.userinfo(&tokens.access_token).await? {
                email = email.or(info.email);
                verified = verified.or(info.email_verified);
                name = name.or(info.name);
                picture = picture.or(info.picture);
            }
        }
        let email = email.ok_or_else(|| AuthError::Token("provider returned no email".into()))?;
        Ok(Identity {
            provider: self.provider.name.clone(),
            subject: claims.sub,
            email: email.trim().to_lowercase(),
            email_verified: verified.unwrap_or(false),
            name,
            picture,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_verifier() {
        let (verifier, challenge) = pkce_pair();
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, expected);
        assert!(verifier.len() >= 43);
    }

    #[test]
    fn random_tokens_differ() {
        assert_ne!(random_token(16), random_token(16));
    }
}
