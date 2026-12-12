//! Panel mínimo del dueño de la instancia: ver cuánto hay y suspender o borrar lo que sobra.

use axum::{
    extract::{Path, Query, State},
    routing::{get, patch},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    auth::AdminUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

async fn stats(State(state): State<AppState>, _admin: AdminUser) -> ApiResult<Json<Value>> {
    let (users, organizations, projects, tasks, documents, messages, db_bytes): (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from users), (select count(*) from organizations), (select count(*) from projects),
                (select count(*) from tasks), (select count(*) from documents), (select count(*) from chat_messages),
                pg_database_size(current_database())",
    )
    .fetch_one(&state.db)
    .await?;
    let online = state.presence.lock().unwrap().len();
    Ok(Json(
        json!({ "users": users, "organizations": organizations, "projects": projects, "tasks": tasks, "documents": documents, "messages": messages, "databaseBytes": db_bytes, "online": online }),
    ))
}

#[derive(Deserialize)]
struct SearchQuery {
    search: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct AdminUserRow {
    id: Uuid,
    email: String,
    name: String,
    is_admin: bool,
    suspended: bool,
    created_at: DateTime<Utc>,
    organizations: i64,
}

async fn users(
    State(state): State<AppState>,
    _admin: AdminUser,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let like = q
        .search
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("%{}%", s.trim()));
    let rows: Vec<AdminUserRow> = sqlx::query_as(
        "select u.id, u.email, u.name, u.is_admin, u.suspended, u.created_at,
                (select count(*) from organization_members m where m.user_id = u.id) as organizations
         from users u where ($1::text is null or u.email ilike $1 or u.name ilike $1) order by u.created_at desc limit 200",
    )
    .bind(like)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "items": rows })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateUser {
    suspended: Option<bool>,
    is_admin: Option<bool>,
}

async fn update_user(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateUser>,
) -> ApiResult<Json<Value>> {
    if id == admin.0.id && (b.suspended == Some(true) || b.is_admin == Some(false)) {
        return Err(ApiError::bad_request("You cannot lock yourself out"));
    }
    sqlx::query("update users set suspended = coalesce($2, suspended), is_admin = coalesce($3, is_admin), updated_at = now() where id = $1")
        .bind(id)
        .bind(b.suspended)
        .bind(b.is_admin)
        .execute(&state.db)
        .await?;
    if b.suspended == Some(true) {
        sqlx::query("delete from sessions where user_id = $1")
            .bind(id)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn delete_user(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    if id == admin.0.id {
        return Err(ApiError::bad_request("You cannot delete yourself"));
    }
    // Un espacio cuyo único propietario se va quedaría huérfano: se bloquea.
    let sole: Option<(i32,)> = sqlx::query_as(
        "select 1 from organization_members m where m.user_id = $1 and m.role = 'owner'
         and not exists (select 1 from organization_members o where o.organization_id = m.organization_id and o.role = 'owner' and o.user_id <> $1) limit 1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if sole.is_some() {
        return Err(ApiError::conflict(
            "SOLE_OWNER",
            "This user is the only owner of a organization; delete or transfer it first",
        ));
    }
    sqlx::query("delete from users where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct AdminSpaceRow {
    id: Uuid,
    name: String,
    slug: String,
    created_at: DateTime<Utc>,
    members: i64,
    projects: i64,
}

async fn organizations(
    State(state): State<AppState>,
    _admin: AdminUser,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let like = q
        .search
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("%{}%", s.trim()));
    let rows: Vec<AdminSpaceRow> = sqlx::query_as(
        "select s.id, s.name, s.slug, s.created_at,
                (select count(*) from organization_members m where m.organization_id = s.id) as members,
                (select count(*) from projects p where p.organization_id = s.id) as projects
         from organizations s where ($1::text is null or s.name ilike $1 or s.slug ilike $1) order by s.created_at desc limit 200",
    )
    .bind(like)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "items": rows })))
}

async fn delete_organization(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    sqlx::query("delete from organizations where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/stats", get(stats))
        .route("/admin/users", get(users))
        .route("/admin/users/{id}", patch(update_user).delete(delete_user))
        .route("/admin/organizations", get(organizations))
        .route(
            "/admin/organizations/{id}",
            axum::routing::delete(delete_organization),
        )
}
