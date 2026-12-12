//! `GET /api/events`: un flujo SSE por pestaña con los cambios que le conciernen a la persona,
//! y la presencia (quién está en línea) derivada de esas conexiones.

use std::{convert::Infallible, time::Duration};

use axum::{
    extract::{Path, State},
    response::sse::{Event as SseEvent, KeepAlive, Sse},
    routing::get,
    Json, Router,
};
use futures_util::{Stream, StreamExt};
use serde_json::{json, Value};
use tokio_stream::wrappers::{errors::BroadcastStreamRecvError, BroadcastStream, IntervalStream};
use uuid::Uuid;

use crate::{
    access::{self, OrganizationRole},
    auth::AuthUser,
    error::ApiResult,
    state::AppState,
};

/// Personas con las que compartes algún espacio: a ellas les llega tu presencia.
async fn peers(state: &AppState, user_id: Uuid) -> Vec<Uuid> {
    sqlx::query_as::<_, (Uuid,)>(
        "select distinct b.user_id from organization_members a join organization_members b on b.organization_id = a.organization_id where a.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map(|r| r.into_iter().map(|(u,)| u).collect())
    .unwrap_or_default()
}

struct PresenceGuard {
    state: AppState,
    user_id: Uuid,
}

impl PresenceGuard {
    fn new(state: AppState, user_id: Uuid) -> Self {
        let first = {
            let mut p = state.presence.lock().unwrap();
            let n = p.entry(user_id).or_insert(0);
            *n += 1;
            *n == 1
        };
        if first {
            Self::announce(state.clone(), user_id, true);
        }
        Self { state, user_id }
    }

    fn announce(state: AppState, user_id: Uuid, online: bool) {
        tokio::spawn(async move {
            let audience = peers(&state, user_id).await;
            let mut recipients = audience;
            if !recipients.contains(&user_id) {
                recipients.push(user_id);
            }
            for r in recipients {
                state.events.emit(
                    "evento",
                    json!({ "tipo": "presencia", "userId": user_id, "presencia": if online { "AVAILABLE" } else { "OFFLINE" }, "at": chrono::Utc::now(), "mio": r == user_id }),
                    vec![r],
                );
            }
        });
    }
}

impl Drop for PresenceGuard {
    fn drop(&mut self) {
        let last = {
            let mut p = self.state.presence.lock().unwrap();
            match p.get_mut(&self.user_id) {
                Some(n) if *n > 1 => {
                    *n -= 1;
                    false
                }
                _ => {
                    p.remove(&self.user_id);
                    true
                }
            }
        };
        if last {
            Self::announce(self.state.clone(), self.user_id, false);
        }
    }
}

async fn stream(
    State(state): State<AppState>,
    user: AuthUser,
) -> (
    [(axum::http::HeaderName, &'static str); 1],
    Sse<impl Stream<Item = Result<SseEvent, Infallible>>>,
) {
    let rx = state.events.subscribe();
    let guard = PresenceGuard::new(state.clone(), user.id);
    let uid = user.id;
    let events = BroadcastStream::new(rx).filter_map(move |item| {
        let _keep = &guard; // la conexión vive mientras viva el flujo
        async move {
            match item {
                Ok(ev) if ev.audience.contains(&uid) => Some(Ok(SseEvent::default()
                    .event(ev.kind.clone())
                    .json_data(&ev.data)
                    .unwrap_or_default())),
                Ok(_) => None,
                // Si el cliente se quedó atrás, se le pide que vuelva a cargar lo que tenga abierto.
                Err(BroadcastStreamRecvError::Lagged(_)) => {
                    Some(Ok(SseEvent::default().event("resync").data("{}")))
                }
            }
        }
    });
    // El navegador vigila que lleguen latidos con nombre: un comentario SSE no lo ve `EventSource`.
    let beats = IntervalStream::new(tokio::time::interval(Duration::from_secs(20)))
        .map(|_| Ok(SseEvent::default().event("latido").data("{}")));
    let sse = Sse::new(futures_util::stream::select(events, beats))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(25)));
    // `no-transform`: el proxy de Next comprime con gzip todo lo que pasa por sus rewrites y, con un flujo
    // SSE, retiene los eventos en el búfer del compresor: en el navegador no llegaría nada hasta cerrarse.
    (
        [(axum::http::header::CACHE_CONTROL, "no-cache, no-transform")],
        sse,
    )
}

async fn organization_presence(
    State(state): State<AppState>,
    user: AuthUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    access::require_organization(&state.db, &user, organization_id, OrganizationRole::Member)
        .await?;
    let members: Vec<(Uuid,)> =
        sqlx::query_as("select user_id from organization_members where organization_id = $1")
            .bind(organization_id)
            .fetch_all(&state.db)
            .await?;
    let online: Vec<Uuid> = {
        let p = state.presence.lock().unwrap();
        members
            .into_iter()
            .map(|(u,)| u)
            .filter(|u| p.contains_key(u))
            .collect()
    };
    Ok(Json(json!({ "online": online })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/events", get(stream))
        .route("/organizations/{id}/presence", get(organization_presence))
}
