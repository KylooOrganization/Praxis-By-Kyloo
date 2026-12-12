//! Autenticación: sesiones por cookie, tokens personales y el flujo OIDC.
//!
//! Sin contraseñas. Se entra con Kyloo Accounts o con Google (mismo código, distinto emisor).
//! La sesión es un identificador opaco: en la base solo vive su SHA-256.

use axum::{
    extract::{FromRequestParts, Path, Query, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
    util::{sha256, valid_email},
};

pub const SESSION_COOKIE: &str = "praxis_session";
const SESSION_DAYS: i64 = 30;
/// El `last_used_at` de la sesión solo se refresca si pasó más de esto, para no escribir en cada petición.
const TOUCH_AFTER: Duration = Duration::minutes(10);

/// Quien hace la petición.
#[derive(Clone, Debug)]
pub struct AuthUser {
    pub id: Uuid,
    pub email: String,
    pub is_admin: bool,
    /// Un token personal solo vale dentro de un espacio. Con sesión de navegador es `None`.
    pub scope_organization: Option<Uuid>,
}

/// Añade a un 401 del MCP la pista de dónde empieza el OAuth (RFC 9728): sin ella, ChatGPT o
/// Claude no saben que pueden conectarse con una cuenta Kyloo.
fn challenge(state: &AppState, error: ApiError, is_mcp: bool) -> ApiError {
    if !is_mcp {
        return error;
    }
    let base = state.config.public_url.trim_end_matches('/');
    error.with_challenge(format!(
        r#"Bearer resource_metadata="{base}/.well-known/oauth-protected-resource""#
    ))
}

/// Un token de acceso de Kyloo: quién es (por `sub`), con qué organización lo conectó y qué permisos le dio.
async fn kyloo_bearer(
    state: &AppState,
    bearer: &str,
    is_mcp: bool,
) -> Result<(Uuid, String, bool, Uuid, Vec<String>), ApiError> {
    let denied = || challenge(state, ApiError::unauthorized(), is_mcp);
    let kyloo = state.kyloo.as_ref().ok_or_else(denied)?;
    let claims = kyloo
        .verify_access_token(bearer)
        .await
        .map_err(|e| match e {
            // Una caída de Kyloo no es un token malo: que el cliente reintente, no que vuelva a autorizar.
            kyloo_auth::KylooError::Unavailable(_) => ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "AUTH_UNAVAILABLE",
                "Kyloo Accounts is not reachable",
            ),
            _ => denied(),
        })?;
    let reference = claims.connection_id.ok_or_else(denied)?;
    let row: Option<(Uuid, String, bool, Uuid, Vec<String>, Uuid)> = sqlx::query_as(
        "select u.id, u.email, u.is_admin, c.organization_id, c.scopes, c.id
         from mcp_connections c
         join users u on u.id = c.user_id
         join identities i on i.user_id = u.id and i.provider = 'kyloo' and i.subject = $2
         where c.reference_id = $1 and c.revoked_at is null and not u.suspended",
    )
    .bind(&reference)
    .bind(&claims.sub)
    .fetch_optional(&state.db)
    .await?;
    let (id, email, is_admin, organization_id, scopes, connection) = row.ok_or_else(denied)?;
    let _ = sqlx::query("update mcp_connections set last_used_at = now() where id = $1 and (last_used_at is null or last_used_at < now() - interval '10 minutes')")
        .bind(connection)
        .execute(&state.db)
        .await;
    Ok((id, email, is_admin, organization_id, scopes))
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        // 1) Bearer: un token personal (`prx_…`) o un token de acceso de Kyloo (OAuth del MCP).
        if let Some(bearer) = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        {
            let is_mcp = parts.uri.path().ends_with("/mcp");
            let (id, email, is_admin, organization_id, scopes) = if bearer.starts_with("prx_") {
                let row: Option<(Uuid, String, bool, Uuid, Vec<String>)> = sqlx::query_as(
                    "select u.id, u.email, u.is_admin, t.organization_id, t.scopes
                     from personal_tokens t join users u on u.id = t.user_id
                     where t.token_hash = $1 and t.revoked_at is null and not u.suspended
                       and (t.expires_at is null or t.expires_at > now())",
                )
                .bind(sha256(bearer))
                .fetch_optional(&state.db)
                .await?;
                let row = row.ok_or_else(|| challenge(state, ApiError::unauthorized(), is_mcp))?;
                let _ = sqlx::query("update personal_tokens set last_used_at = now() where token_hash = $1 and (last_used_at is null or last_used_at < now() - interval '10 minutes')")
                    .bind(sha256(bearer))
                    .execute(&state.db)
                    .await;
                row
            } else {
                kyloo_bearer(state, bearer, is_mcp).await?
            };
            // El alcance se decide por el verbo. `/api/mcp` es un POST que también lee: ahí se
            // comprueba herramienta a herramienta, porque cada una vuelve a pasar por aquí.
            let needed = match parts.method.as_str() {
                "DELETE" => "delete",
                "POST" | "PUT" | "PATCH" => "write",
                _ => "read",
            };
            if !is_mcp && !scopes.iter().any(|s| s == needed) {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "TOKEN_SCOPE",
                    format!("This token cannot {needed}"),
                ));
            }
            return Ok(AuthUser {
                id,
                email,
                is_admin,
                scope_organization: Some(organization_id),
            });
        }

        // 2) Sesión de navegador.
        let token = cookie_value(&parts.headers, SESSION_COOKIE).ok_or_else(|| {
            challenge(
                state,
                ApiError::unauthorized(),
                parts.uri.path().ends_with("/mcp"),
            )
        })?;
        let hash = sha256(&token);
        let row: Option<(Uuid, String, bool, chrono::DateTime<Utc>)> = sqlx::query_as(
            "select u.id, u.email, u.is_admin, s.last_used_at
             from sessions s join users u on u.id = s.user_id
             where s.token_hash = $1 and s.expires_at > now() and not u.suspended",
        )
        .bind(&hash)
        .fetch_optional(&state.db)
        .await?;
        let (id, email, is_admin, last_used) = row.ok_or_else(ApiError::unauthorized)?;
        if Utc::now() - last_used > TOUCH_AFTER {
            let _ = sqlx::query("update sessions set last_used_at = now(), expires_at = now() + make_interval(days => $2) where token_hash = $1")
                .bind(&hash)
                .bind(SESSION_DAYS as i32)
                .execute(&state.db)
                .await;
        }
        Ok(AuthUser {
            id,
            email,
            is_admin,
            scope_organization: None,
        })
    }
}

/// Exige además ser administrador de la instancia.
pub struct AdminUser(pub AuthUser);

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.is_admin && user.scope_organization.is_none() {
            Ok(AdminUser(user))
        } else {
            Err(ApiError::forbidden("Instance administrators only"))
        }
    }
}

fn session_cookie(state: &AppState, token: &str, max_age_days: i64) -> String {
    let secure = if state.config.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}",
        max_age_days * 86_400
    )
}

async fn create_session(
    state: &AppState,
    user_id: Uuid,
    user_agent: Option<&str>,
) -> ApiResult<String> {
    let token = praxis_oidc::random_token(32);
    sqlx::query(
        "insert into sessions (user_id, token_hash, user_agent, expires_at)
         values ($1, $2, $3, now() + make_interval(days => $4))",
    )
    .bind(user_id)
    .bind(sha256(&token))
    .bind(user_agent)
    .bind(SESSION_DAYS as i32)
    .execute(&state.db)
    .await?;
    Ok(token)
}

struct Resolved {
    user_id: Uuid,
}

/// Todo el mundo tiene una organización personal desde el primer acceso: así siempre hay una activa
/// y ninguna pantalla se queda sin dónde crear su primer proyecto.
async fn create_personal_organization(
    db: &sqlx::PgPool,
    user_id: Uuid,
    display: &str,
) -> ApiResult<()> {
    let first = display.split_whitespace().next().unwrap_or(display);
    let name = format!("Organización de {first}");
    let slug = format!(
        "{}-{}",
        crate::util::slugify(first),
        crate::util::random_suffix()
    );
    let (org_id,): (Uuid,) = sqlx::query_as(
        "insert into organizations (name, slug, personal, created_by) values ($1, $2, true, $3) returning id",
    )
    .bind(name)
    .bind(slug)
    .bind(user_id)
    .fetch_one(db)
    .await?;
    sqlx::query("insert into organization_members (organization_id, user_id, role) values ($1, $2, 'owner')")
        .bind(org_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Encuentra o crea el usuario de una identidad. Enlaza por correo **solo** si el proveedor lo verificó.
async fn resolve_identity(
    state: &AppState,
    provider: &str,
    subject: &str,
    email: &str,
    email_verified: bool,
    name: Option<&str>,
    picture: Option<&str>,
) -> ApiResult<Resolved> {
    let email = email.trim().to_lowercase();
    let existing: Option<(Uuid,)> =
        sqlx::query_as("select user_id from identities where provider = $1 and subject = $2")
            .bind(provider)
            .bind(subject)
            .fetch_optional(&state.db)
            .await?;
    let user_id = if let Some((id,)) = existing {
        id
    } else {
        if !email_verified && provider != "dev" {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "EMAIL_NOT_VERIFIED",
                "The provider did not verify this email",
            ));
        }
        let by_email: Option<(Uuid,)> =
            sqlx::query_as("select id from users where lower(email) = $1")
                .bind(&email)
                .fetch_optional(&state.db)
                .await?;
        let user_id = match by_email {
            Some((id,)) => id,
            None => {
                let display = name
                    .map(str::to_string)
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| email.split('@').next().unwrap_or("").to_string());
                let (id,): (Uuid,) = sqlx::query_as(
                    "insert into users (email, name, avatar_url) values ($1, $2, $3) returning id",
                )
                .bind(&email)
                .bind(&display)
                .bind(picture)
                .fetch_one(&state.db)
                .await?;
                create_personal_organization(&state.db, id, &display).await?;
                id
            }
        };
        sqlx::query(
            "insert into identities (user_id, provider, subject, email, email_verified)
             values ($1, $2, $3, $4, $5) on conflict do nothing",
        )
        .bind(user_id)
        .bind(provider)
        .bind(subject)
        .bind(&email)
        .bind(email_verified)
        .execute(&state.db)
        .await?;
        user_id
    };

    // Quien ya existía sin foto (o entró antes de que se pidiera) la recibe ahora; una foto que
    // la persona haya puesto a mano no se pisa.
    if let Some(picture) = picture.filter(|p| p.starts_with("https://")) {
        sqlx::query("update users set avatar_url = $2 where id = $1 and avatar_url is null")
            .bind(user_id)
            .bind(picture)
            .execute(&state.db)
            .await?;
    }

    if state.config.admin_emails.contains(&email) {
        sqlx::query("update users set is_admin = true where id = $1")
            .bind(user_id)
            .execute(&state.db)
            .await?;
    }
    let suspended: (bool,) = sqlx::query_as("select suspended from users where id = $1")
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;
    if suspended.0 {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "ACCOUNT_SUSPENDED",
            "Account suspended",
        ));
    }
    Ok(Resolved { user_id })
}

/// Solo rutas internas: evita que `redirect` sea un redireccionamiento abierto.
fn safe_redirect(input: Option<&str>) -> String {
    match input {
        Some(p) if p.starts_with('/') && !p.starts_with("//") && !p.contains('\\') => p.to_string(),
        _ => "/".to_string(),
    }
}

#[derive(Deserialize)]
struct StartQuery {
    redirect: Option<String>,
}

async fn providers(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "providers": state.config.providers.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "devLogin": state.config.development,
    }))
}

async fn start(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    Query(q): Query<StartQuery>,
) -> ApiResult<Redirect> {
    let client = state.oidc.get(&provider).ok_or_else(ApiError::not_found)?;
    let (verifier, challenge) = praxis_oidc::pkce_pair();
    let login_state = praxis_oidc::random_token(24);
    let nonce = praxis_oidc::random_token(24);
    sqlx::query("delete from oidc_logins where created_at < now() - interval '15 minutes'")
        .execute(&state.db)
        .await?;
    sqlx::query(
        "insert into oidc_logins (state, provider, nonce, code_verifier, redirect_to) values ($1,$2,$3,$4,$5)",
    )
    .bind(&login_state)
    .bind(&provider)
    .bind(&nonce)
    .bind(&verifier)
    .bind(safe_redirect(q.redirect.as_deref()))
    .execute(&state.db)
    .await?;
    let redirect_uri = format!("{}/api/auth/{}/callback", state.config.public_url, provider);
    let url = client
        .authorization_url(&redirect_uri, &login_state, &nonce, &challenge)
        .await
        .map_err(ApiError::internal)?;
    Ok(Redirect::to(&url))
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn login_error(code: &str) -> Response {
    Redirect::to(&format!("/auth/login?error={code}")).into_response()
}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Query(q): Query<CallbackQuery>,
) -> ApiResult<Response> {
    let Some(client) = state.oidc.get(&provider) else {
        return Err(ApiError::not_found());
    };
    if q.error.is_some() {
        return Ok(login_error("ACCESS_DENIED"));
    }
    let (Some(code), Some(login_state)) = (q.code, q.state) else {
        return Ok(login_error("BAD_REQUEST"));
    };

    let pending: Option<(String, String, String, String)> = sqlx::query_as(
        "delete from oidc_logins where state = $1 and created_at > now() - interval '15 minutes'
         returning provider, nonce, code_verifier, redirect_to",
    )
    .bind(&login_state)
    .fetch_optional(&state.db)
    .await?;
    let Some((pending_provider, nonce, verifier, redirect_to)) = pending else {
        return Ok(login_error("LOGIN_EXPIRED"));
    };
    if pending_provider != provider {
        return Ok(login_error("BAD_REQUEST"));
    }

    let redirect_uri = format!("{}/api/auth/{}/callback", state.config.public_url, provider);
    let tokens = match client.exchange_code(&code, &redirect_uri, &verifier).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("oidc exchange failed: {e}");
            return Ok(login_error("PROVIDER_ERROR"));
        }
    };
    let identity = match client.identity(&tokens, &nonce).await {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!("oidc identity failed: {e}");
            return Ok(login_error("PROVIDER_ERROR"));
        }
    };
    let resolved = match resolve_identity(
        &state,
        &identity.provider,
        &identity.subject,
        &identity.email,
        identity.email_verified,
        identity.name.as_deref(),
        identity.picture.as_deref(),
    )
    .await
    {
        Ok(r) => r,
        Err(e) => return Ok(login_error(e.code)),
    };
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let token = create_session(&state, resolved.user_id, ua).await?;
    let mut res = Redirect::to(&redirect_to).into_response();
    res.headers_mut().append(
        header::SET_COOKIE,
        HeaderValue::from_str(&session_cookie(&state, &token, SESSION_DAYS))
            .map_err(ApiError::internal)?,
    );
    Ok(res)
}

#[derive(Deserialize)]
struct DevLogin {
    email: String,
    name: Option<String>,
}

/// Solo en desarrollo: entra como cualquier correo, sin proveedor. Sirve para las pruebas.
async fn dev_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<DevLogin>,
) -> ApiResult<Response> {
    if !state.config.development {
        return Err(ApiError::not_found());
    }
    if !valid_email(&body.email) {
        return Err(ApiError::validation("Invalid email"));
    }
    let email = body.email.trim().to_lowercase();
    let resolved = resolve_identity(
        &state,
        "dev",
        &email,
        &email,
        true,
        body.name.as_deref(),
        None,
    )
    .await?;
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let token = create_session(&state, resolved.user_id, ua).await?;
    let mut res = Json(json!({ "userId": resolved.user_id })).into_response();
    res.headers_mut().append(
        header::SET_COOKIE,
        HeaderValue::from_str(&session_cookie(&state, &token, SESSION_DAYS))
            .map_err(ApiError::internal)?,
    );
    Ok(res)
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        sqlx::query("delete from sessions where token_hash = $1")
            .bind(sha256(&token))
            .execute(&state.db)
            .await?;
    }
    let mut res = Json(json!({ "ok": true })).into_response();
    res.headers_mut().append(
        header::SET_COOKIE,
        HeaderValue::from_str(&session_cookie(&state, "", 0)).map_err(ApiError::internal)?,
    );
    Ok(res)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/providers", get(providers))
        .route("/auth/dev-login", post(dev_login))
        .route("/auth/logout", post(logout))
        .route("/auth/{provider}/start", get(start))
        .route("/auth/{provider}/callback", get(callback))
}
