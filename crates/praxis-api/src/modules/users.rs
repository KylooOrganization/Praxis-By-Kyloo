use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub locale: String,
    pub theme: String,
    pub presence: String,
    pub is_admin: bool,
}

pub const LOCALES: [&str; 2] = ["es-MX", "en"];
pub const PRESENCES: [&str; 6] = [
    "AVAILABLE",
    "BUSY",
    "IN_MEETING",
    "EATING",
    "AWAY",
    "DO_NOT_DISTURB",
];
pub const THEMES: [&str; 3] = ["dark", "light", "system"];

async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Me>> {
    let me: Me = sqlx::query_as(
        "select id, email, name, avatar_url, locale, theme, presence, is_admin from users where id = $1",
    )
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(me))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateMe {
    name: Option<String>,
    locale: Option<String>,
    theme: Option<String>,
    presence: Option<String>,
    avatar_url: Option<Option<String>>,
}

async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<UpdateMe>,
) -> ApiResult<Json<Me>> {
    if let Some(n) = &b.name {
        if n.trim().is_empty() || n.len() > 80 {
            return Err(ApiError::validation("Name must be 1-80 characters"));
        }
    }
    if let Some(l) = &b.locale {
        if !LOCALES.contains(&l.as_str()) {
            return Err(ApiError::validation("Unsupported locale"));
        }
    }
    if let Some(t) = &b.theme {
        if !THEMES.contains(&t.as_str()) {
            return Err(ApiError::validation("Unsupported theme"));
        }
    }
    if let Some(p) = &b.presence {
        if !PRESENCES.contains(&p.as_str()) {
            return Err(ApiError::validation("Unsupported presence"));
        }
    }
    sqlx::query(
        "update users set
            name = coalesce($2, name), locale = coalesce($3, locale), theme = coalesce($4, theme),
            presence = coalesce($5, presence),
            avatar_url = case when $6 then $7 else avatar_url end,
            updated_at = now()
         where id = $1",
    )
    .bind(user.id)
    .bind(b.name.as_deref().map(str::trim))
    .bind(b.locale)
    .bind(b.theme)
    .bind(b.presence)
    .bind(b.avatar_url.is_some())
    .bind(b.avatar_url.flatten())
    .execute(&state.db)
    .await?;
    me(State(state), user).await
}

#[derive(Deserialize)]
struct DirectoryQuery {
    /// Ids separados por comas.
    ids: Option<String>,
}

#[derive(Serialize)]
struct Directory {
    items: Vec<Me>,
    total: usize,
}

/// `GET /users?ids=a,b`: perfiles de personas con las que compartes organización (y el tuyo).
/// No hay listado abierto de cuentas: sin `ids` devuelve vacío.
async fn directory(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<DirectoryQuery>,
) -> ApiResult<Json<Directory>> {
    let ids: Vec<Uuid> = q
        .ids
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .take(200)
        .collect();
    if ids.is_empty() {
        return Ok(Json(Directory {
            items: vec![],
            total: 0,
        }));
    }
    let items: Vec<Me> = sqlx::query_as(
        "select u.id, u.email, u.name, u.avatar_url, u.locale, u.theme, u.presence, false as is_admin
         from users u
         where u.id = any($2)
           and (u.id = $1 or exists (
                select 1 from organization_members a join organization_members b on a.organization_id = b.organization_id
                where a.user_id = $1 and b.user_id = u.id))",
    )
    .bind(user.id)
    .bind(&ids)
    .fetch_all(&state.db)
    .await?;
    let total = items.len();
    Ok(Json(Directory { items, total }))
}

/// Borra una cuenta y lo que solo era suyo: sus organizaciones personales se van con ella.
/// La usan `DELETE /me` y el evento `user.deleted` de Kyloo.
pub async fn delete_account(tx: &mut sqlx::PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "delete from organizations o where exists (select 1 from organization_members m where m.organization_id = o.id and m.user_id = $1 and m.role = 'owner')
           and not exists (select 1 from organization_members m where m.organization_id = o.id and m.user_id <> $1 and m.role = 'owner')
           and o.personal",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("delete from users where id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

/// `DELETE /me`: borra tu cuenta. Las organizaciones de las que eres el único dueño se van con ella.
async fn delete_me(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    if user.scope_organization.is_some() {
        return Err(ApiError::forbidden(
            "Personal tokens cannot delete the account",
        ));
    }
    let mut tx = state.db.begin().await?;
    delete_account(&mut tx, user.id).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", get(me).patch(update_me).delete(delete_me))
        .route("/users", get(directory))
}
