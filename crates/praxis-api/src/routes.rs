//! Montaje del router: la API bajo `/api` y, si existe, la app web estática como respaldo.

use axum::{
    extract::{DefaultBodyLimit, Request},
    http::header::CONTENT_TYPE,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::json;
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::modules;
use crate::{auth, state::AppState};

/// Axum responde en texto plano a un cuerpo mal formado, a un campo desconocido o a una ruta
/// inexistente. La pantalla espera siempre `{ error: { code, message } }`: se reescribe aquí.
async fn json_errors(req: Request, next: Next) -> Response {
    let res = next.run(req).await;
    let status = res.status();
    let is_plain = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/plain"));
    if !status.is_client_error() || !is_plain {
        return res;
    }
    let (_, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, 16 * 1024)
        .await
        .unwrap_or_default();
    let message = String::from_utf8_lossy(&bytes).trim().to_string();
    let code = match status.as_u16() {
        400 | 422 => "VALIDATION_FAILED",
        404 => "NOT_FOUND",
        405 => "METHOD_NOT_ALLOWED",
        413 => "PAYLOAD_TOO_LARGE",
        415 => "UNSUPPORTED_MEDIA_TYPE",
        _ => "BAD_REQUEST",
    };
    (
        status,
        Json(json!({ "error": { "code": code, "message": message } })),
    )
        .into_response()
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "ok": true }))
}

pub fn build(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .merge(auth::router())
        .merge(modules::users::router())
        .merge(modules::organizations::router())
        .merge(modules::invitations::router())
        .merge(modules::projects::router())
        .merge(modules::boards::router())
        .merge(modules::workspaces::router())
        .merge(modules::tasks::router())
        .merge(modules::task_extras::router())
        .merge(modules::sprints::router())
        .merge(modules::documents::router())
        .merge(modules::images::router())
        .merge(modules::chat::router())
        .merge(modules::tokens::router())
        .merge(modules::mcp::router())
        .merge(modules::kyloo_oauth::router())
        .merge(modules::admin::router())
        .merge(modules::realtime::router())
        .merge(modules::notifications::router())
        .merge(modules::push::router())
        // Los adjuntos pueden pesar; el tope fino lo aplica cada ruta.
        .layer(DefaultBodyLimit::max(26 * 1024 * 1024))
        .layer(middleware::from_fn(json_errors));

    let app = Router::new().nest("/api", api).with_state(state.clone());

    app.layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
}
