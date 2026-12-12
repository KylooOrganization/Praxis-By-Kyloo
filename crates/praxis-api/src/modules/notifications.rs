//! Bandeja de avisos. Cada aviso se guarda y además se empuja en vivo por SSE.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{auth::AuthUser, error::ApiResult, state::AppState};

/// Crea un aviso para `user_id` y lo emite en vivo. Los fallos solo se registran:
/// un aviso perdido no debe tumbar la acción que lo originó.
pub async fn notify(state: &AppState, user_id: Uuid, kind: &str, data: Value) {
    let res = sqlx::query("insert into notifications (user_id, kind, data) values ($1, $2, $3)")
        .bind(user_id)
        .bind(kind)
        .bind(&data)
        .execute(&state.db)
        .await;
    if let Err(e) = res {
        tracing::warn!("could not store notification: {e}");
        return;
    }
    let v = shape(state, kind, &data).await;
    state.events.emit(
        "evento",
        json!({ "tipo": "aviso", "type": v.kind, "actorId": v.actor_id, "actorName": v.actor_name, "projectId": v.project_id, "projectName": v.project_name,
                "projectSlug": v.project_slug, "taskId": v.task_id, "taskTitle": v.task_title, "at": Utc::now() }),
        vec![user_id],
    );
    crate::modules::push::send_to_user(state, user_id, kind, &data);
}

/// Un aviso con la forma que lee la pantalla: tipo en mayúsculas y los nombres copiados del momento.
struct Shaped {
    kind: &'static str,
    actor_id: Option<Uuid>,
    actor_name: Option<String>,
    project_id: Option<Uuid>,
    project_name: Option<String>,
    project_slug: Option<String>,
    task_id: Option<Uuid>,
    task_title: Option<String>,
}

fn uuid_of(data: &Value, key: &str) -> Option<Uuid> {
    data.get(key)
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
}

async fn shape(state: &AppState, kind: &str, data: &Value) -> Shaped {
    let actor_id = uuid_of(data, "actorId");
    let project_id = uuid_of(data, "projectId");
    let actor_name = match actor_id {
        Some(a) => sqlx::query_as::<_, (String,)>("select name from users where id = $1")
            .bind(a)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .map(|r| r.0),
        None => None,
    };
    let (project_name, project_slug) = match project_id {
        Some(p) => {
            sqlx::query_as::<_, (String, String)>("select name, slug from projects where id = $1")
                .bind(p)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten()
                .map(|r| (Some(r.0), Some(r.1)))
                .unwrap_or((None, None))
        }
        None => (None, None),
    };
    let kind = match kind {
        "task.assigned" => "TASK_ASSIGNED",
        "task.commented" => "TASK_COMMENTED",
        "invitation.received" => "INVITATION_RECEIVED",
        "invitation.accepted" => "INVITATION_ACCEPTED",
        "project.added" => "PROJECT_ADDED",
        _ => "PROJECT_ADDED",
    };
    Shaped {
        kind,
        actor_id,
        actor_name,
        project_id,
        project_name,
        project_slug,
        task_id: uuid_of(data, "taskId"),
        task_title: data
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    kind: String,
    data: Value,
    read_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    unread_only: Option<bool>,
    limit: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let rows: Vec<Row> = sqlx::query_as(
        "select id, kind, data, read_at, created_at from notifications
         where user_id = $1 and (not $2 or read_at is null) order by created_at desc limit $3",
    )
    .bind(user.id)
    .bind(q.unread_only.unwrap_or(false))
    .bind(q.limit.unwrap_or(50).clamp(1, 100))
    .fetch_all(&state.db)
    .await?;
    let (unread, total): (i64, i64) = sqlx::query_as("select count(*) filter (where read_at is null), count(*) from notifications where user_id = $1")
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let v = shape(&state, &r.kind, &r.data).await;
        items.push(json!({
            "id": r.id, "userId": user.id, "type": v.kind, "actorId": v.actor_id, "projectId": v.project_id, "projectName": v.project_name,
            "taskId": v.task_id, "taskTitle": v.task_title, "readAt": r.read_at, "createdAt": r.created_at,
        }));
    }
    Ok(Json(
        json!({ "items": items, "total": total, "unread": unread }),
    ))
}

async fn mark_read(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    sqlx::query("update notifications set read_at = now() where id = $1 and user_id = $2 and read_at is null")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn mark_all_read(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    sqlx::query("update notifications set read_at = now() where user_id = $1 and read_at is null")
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me/notifications", get(list))
        .route("/me/notifications/read-all", post(mark_all_read))
        .route(
            "/me/notifications/{id}/read",
            post(mark_read).patch(mark_read),
        )
}
