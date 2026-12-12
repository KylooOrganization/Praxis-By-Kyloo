//! Notificaciones push (Web Push). Se completa en su fase; por ahora solo guarda suscripciones.

use axum::{extract::State, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

pub fn send_to_user(_state: &AppState, _user_id: uuid::Uuid, _kind: &str, _data: &Value) {}

#[derive(Deserialize)]
struct Subscription {
    endpoint: String,
    p256dh: String,
    auth: String,
}

async fn subscribe(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<Subscription>,
) -> ApiResult<Json<Value>> {
    if !b.endpoint.starts_with("https://") {
        return Err(ApiError::validation("Invalid endpoint"));
    }
    sqlx::query(
        "insert into push_subscriptions (user_id, endpoint, p256dh, auth) values ($1,$2,$3,$4)
         on conflict (endpoint) do update set user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth",
    )
    .bind(user.id)
    .bind(b.endpoint)
    .bind(b.p256dh)
    .bind(b.auth)
    .execute(&state.db)
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new().route("/me/push-subscriptions", post(subscribe))
}
