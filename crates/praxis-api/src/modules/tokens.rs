//! Tokens personales: dan acceso a un solo espacio desde un agente (MCP) o un script.
//! El valor en claro se muestra una sola vez; en la base solo vive su hash.

use axum::{
    extract::{Path, State},
    routing::{delete, get},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, OrganizationRole},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
    util::sha256,
};

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct TokenView {
    id: Uuid,
    name: String,
    prefix: String,
    organization_id: Uuid,
    organization_name: String,
    scopes: Vec<String>,
    expires_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
}

fn session_only(user: &AuthUser) -> ApiResult<()> {
    if user.scope_organization.is_some() {
        return Err(ApiError::forbidden("Tokens cannot manage tokens"));
    }
    Ok(())
}

async fn list(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Vec<TokenView>>> {
    session_only(&user)?;
    Ok(Json(
        sqlx::query_as(
            "select t.id, t.name, t.prefix, t.organization_id, s.name as organization_name, t.scopes, t.expires_at, t.created_at, t.last_used_at
             from personal_tokens t join organizations s on s.id = t.organization_id
             where t.user_id = $1 and t.revoked_at is null order by t.created_at desc",
        )
        .bind(user.id)
        .fetch_all(&state.db)
        .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewToken {
    name: String,
    organization_id: Uuid,
    scopes: Option<Vec<String>>,
    expires_in_days: Option<i32>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<NewToken>,
) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    let name = b.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::validation("Name must be 1-60 characters"));
    }
    access::require_organization(
        &state.db,
        &user,
        b.organization_id,
        OrganizationRole::Member,
    )
    .await?;
    let (enabled,): (bool,) = sqlx::query_as("select mcp_enabled from organizations where id = $1")
        .bind(b.organization_id)
        .fetch_one(&state.db)
        .await?;
    if !enabled {
        return Err(ApiError::new(
            axum::http::StatusCode::FORBIDDEN,
            "MCP_DISABLED",
            "This organization turned integrations off",
        ));
    }
    let (count,): (i64,) = sqlx::query_as(
        "select count(*) from personal_tokens where user_id = $1 and revoked_at is null",
    )
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    if count >= 20 {
        return Err(ApiError::conflict(
            "TOO_MANY_TOKENS",
            "Revoke a token before creating another",
        ));
    }
    let mut scopes: Vec<String> = vec!["read".into()];
    for sc in b.scopes.unwrap_or_default() {
        if matches!(sc.as_str(), "write" | "delete") && !scopes.contains(&sc) {
            scopes.push(sc);
        }
    }
    let expires_in = b.expires_in_days.filter(|d| (1..=365).contains(d));
    let token = format!("prx_{}", praxis_oidc::random_token(32));
    let (id,): (Uuid,) = sqlx::query_as("insert into personal_tokens (user_id, organization_id, name, prefix, token_hash, scopes, expires_at)
         values ($1,$2,$3,$4,$5,$6, case when $7::int is null then null else now() + make_interval(days => $7) end) returning id")
        .bind(user.id)
        .bind(b.organization_id)
        .bind(name)
        .bind(&token[..8])
        .bind(sha256(&token))
        .bind(&scopes)
        .bind(expires_in)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(json!({ "id": id, "token": token })))
}

async fn revoke(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    let res = sqlx::query("update personal_tokens set revoked_at = now() where id = $1 and user_id = $2 and revoked_at is null")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me/tokens", get(list).post(create))
        .route("/me/tokens/{id}", delete(revoke))
}
