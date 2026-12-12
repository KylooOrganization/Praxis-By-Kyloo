//! Imagen de proyecto y de organización: subir, servir y quitar.
//!
//! Se guardan en `entity_images` (bytea). Las vistas de proyecto y organización calculan `imageUrl` con la
//! marca de tiempo como `?v=`, así que cambiar la imagen invalida la caché del navegador sin más.

use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, OrganizationRole, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

const MAX_IMAGE: usize = 2 * 1024 * 1024;
const MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/webp", "image/gif"];

async fn save(
    state: &AppState,
    kind: &str,
    id: Uuid,
    mut multipart: Multipart,
) -> ApiResult<String> {
    let field = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
        .ok_or_else(|| ApiError::bad_request("No file"))?;
    let mime = field.content_type().unwrap_or("").to_string();
    if !MIMES.contains(&mime.as_str()) {
        return Err(ApiError::validation(
            "The image must be PNG, JPEG, WebP or GIF",
        ));
    }
    let data = field
        .bytes()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    if data.is_empty() || data.len() > MAX_IMAGE {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "The image can be up to 2 MB",
        ));
    }
    let (version,): (i64,) = sqlx::query_as(
        "insert into entity_images (kind, entity_id, mime_type, data) values ($1,$2,$3,$4)
         on conflict (kind, entity_id) do update set mime_type = excluded.mime_type, data = excluded.data, updated_at = now()
         returning extract(epoch from updated_at)::bigint",
    )
    .bind(kind)
    .bind(id)
    .bind(&mime)
    .bind(data.to_vec())
    .fetch_one(&state.db)
    .await?;
    let base = if kind == "project" {
        "projects"
    } else {
        "organizations"
    };
    Ok(format!("/api/{base}/{id}/image?v={version}"))
}

async fn serve(state: &AppState, kind: &str, id: Uuid) -> ApiResult<impl IntoResponse> {
    let row: Option<(String, Vec<u8>)> = sqlx::query_as(
        "select mime_type, data from entity_images where kind = $1 and entity_id = $2",
    )
    .bind(kind)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (mime, data) = row.ok_or_else(ApiError::not_found)?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    Ok((headers, data))
}

async fn clear(state: &AppState, kind: &str, id: Uuid) -> ApiResult<()> {
    sqlx::query("delete from entity_images where kind = $1 and entity_id = $2")
        .bind(kind)
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(())
}

async fn project_get(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<impl IntoResponse> {
    access::require(&state.db, &user, id, Role::Viewer).await?;
    serve(&state, "project", id).await
}

async fn project_set(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    multipart: Multipart,
) -> ApiResult<Json<Value>> {
    access::require(&state.db, &user, id, Role::Admin).await?;
    let url = save(&state, "project", id, multipart).await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    Ok(Json(json!({ "id": id, "imageUrl": url })))
}

async fn project_clear(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    access::require(&state.db, &user, id, Role::Admin).await?;
    clear(&state, "project", id).await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    Ok(Json(json!({ "id": id, "imageUrl": null })))
}

async fn organization_get(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<impl IntoResponse> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Member).await?;
    serve(&state, "organization", id).await
}

async fn organization_set(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    multipart: Multipart,
) -> ApiResult<Json<Value>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Admin).await?;
    let url = save(&state, "organization", id, multipart).await?;
    Ok(Json(json!({ "id": id, "imageUrl": url })))
}

async fn organization_clear(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Admin).await?;
    clear(&state, "organization", id).await?;
    Ok(Json(json!({ "id": id, "imageUrl": null })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/projects/{id}/image",
            get(project_get).post(project_set).delete(project_clear),
        )
        .route(
            "/organizations/{id}/image",
            get(organization_get)
                .post(organization_set)
                .delete(organization_clear),
        )
        .layer(DefaultBodyLimit::max(3 * 1024 * 1024))
}
