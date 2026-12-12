//! Documentos: editor de bloques con guardado versionado (sin edición simultánea).
//!
//! Dos personas pueden abrir el mismo documento; quien guarda con una `baseVersion` vieja recibe
//! 409 `VERSION_CONFLICT` y decide, en vez de que una edición pise a la otra sin avisar.

use axum::{
    body::Body,
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderValue},
    response::Response,
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

const MAX_ASSET_BYTES: usize = 8 * 1024 * 1024;
const MAX_REVISIONS: i64 = 50;

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct DocSummary {
    id: Uuid,
    project_id: Uuid,
    workspace_id: Uuid,
    title: String,
    link_access: String,
    updated_at: DateTime<Utc>,
    updated_by_name: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<DocSummary>>> {
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let like =
        q.q.filter(|s| !s.trim().is_empty())
            .map(|s| format!("%{}%", s.trim().replace('%', "")));
    let rows = sqlx::query_as(
        "select d.id, d.project_id, d.workspace_id, d.title, d.link_access, d.updated_at, u.name as updated_by_name
         from documents d left join users u on u.id = d.updated_by
         where d.project_id = $1 and ($2::text is null or d.title ilike $2 or d.markdown ilike $2)
         order by d.updated_at desc limit 200",
    )
    .bind(project_id)
    .bind(like)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct GetQuery {
    markdown: Option<bool>,
}

#[derive(Deserialize)]
struct ListQuery {
    q: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewDoc {
    title: Option<String>,
    workspace_id: Option<Uuid>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(b): Json<NewDoc>,
) -> ApiResult<Json<Value>> {
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let title = b
        .title
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect::<String>();
    let workspace_id = crate::modules::workspaces::resolve(
        &state,
        user.id,
        project_id,
        b.workspace_id,
        "DOCUMENTS",
    )
    .await?;
    let (id,): (Uuid,) = sqlx::query_as("insert into documents (project_id, workspace_id, title, created_by, updated_by) values ($1,$2,$3,$4,$4) returning id")
        .bind(project_id)
        .bind(workspace_id)
        .bind(title)
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    emit(&state, project_id, id).await;
    Ok(Json(json!({ "id": id })))
}

async fn emit(state: &AppState, project_id: Uuid, id: Uuid) {
    state.events.emit(
        "document.updated",
        json!({ "projectId": project_id, "documentId": id }),
        access::project_audience(&state.db, project_id).await,
    );
}

#[derive(sqlx::FromRow)]
struct DocRow {
    id: Uuid,
    project_id: Uuid,
    workspace_id: Uuid,
    title: String,
    content: Value,
    version: i32,
    link_access: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

/// Resuelve qué puede hacer la persona con el documento: miembros del proyecto con su papel,
/// o cualquier persona con sesión si el enlace lo permite.
async fn doc_access(
    state: &AppState,
    user: &AuthUser,
    doc_id: Uuid,
) -> ApiResult<(DocRow, bool, bool)> {
    let doc: DocRow = sqlx::query_as("select id, project_id, workspace_id, title, content, version, link_access, created_at, updated_at from documents where id = $1")
        .bind(doc_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    match access::project_access(&state.db, user, doc.project_id).await? {
        Some(a) => {
            let can_edit = a.role >= Role::Editor && !a.archived;
            Ok((doc, true, can_edit))
        }
        None if user.scope_organization.is_none() && doc.link_access != "none" => {
            let can_edit = doc.link_access == "edit";
            Ok((doc, true, can_edit))
        }
        None => Err(ApiError::not_found()),
    }
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(q): Query<GetQuery>,
) -> ApiResult<Json<Value>> {
    let (doc, _, can_edit) = doc_access(&state, &user, id).await?;
    let member = access::project_access(&state.db, &user, doc.project_id)
        .await?
        .is_some();
    let markdown: Option<String> = if q.markdown.unwrap_or(false) {
        sqlx::query_as::<_, (String,)>("select markdown from documents where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .map(|r| r.0)
    } else {
        None
    };
    Ok(Json(json!({
        "markdown": markdown,
        "id": doc.id, "projectId": doc.project_id, "workspaceId": doc.workspace_id, "title": doc.title, "mode": if can_edit { "edit" } else { "read" }, "canShare": member && can_edit, "content": doc.content,
        "version": doc.version, "linkAccess": doc.link_access, "canEdit": can_edit, "isMember": member,
        "createdAt": doc.created_at, "updatedAt": doc.updated_at,
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SaveDoc {
    title: Option<String>,
    content: Value,
    markdown: String,
    base_version: i32,
}

async fn save(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<SaveDoc>,
) -> ApiResult<Json<Value>> {
    let (doc, _, can_edit) = doc_access(&state, &user, id).await?;
    if !can_edit {
        return Err(ApiError::forbidden("You cannot edit this document"));
    }
    if b.content.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(ApiError::validation(
            "content must be a ProseMirror document",
        ));
    }
    if b.markdown.len() > 2_000_000 {
        return Err(ApiError::validation("Document too large"));
    }
    let title = b
        .title
        .as_deref()
        .map(|t| t.trim().chars().take(200).collect::<String>());
    let mut tx = state.db.begin().await?;
    // Foto del estado anterior, como mucho una cada cinco minutos.
    sqlx::query(
        "insert into document_revisions (document_id, version, title, content, author_id)
         select id, version, title, content, updated_by from documents d where d.id = $1
           and not exists (select 1 from document_revisions r where r.document_id = d.id and r.created_at > now() - interval '5 minutes')
         on conflict do nothing",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let res: Option<(i32,)> = sqlx::query_as(
        "update documents set title = coalesce($2, title), content = $3, markdown = $4, version = version + 1,
            updated_by = $5, updated_at = now() where id = $1 and version = $6 returning version",
    )
    .bind(id)
    .bind(title)
    .bind(&b.content)
    .bind(&b.markdown)
    .bind(user.id)
    .bind(b.base_version)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((version,)) = res else {
        return Err(ApiError::conflict(
            "VERSION_CONFLICT",
            format!("The document changed (now at version {})", doc.version),
        ));
    };
    sqlx::query("delete from document_revisions where document_id = $1 and id not in (select id from document_revisions where document_id = $1 order by version desc limit $2)")
        .bind(id)
        .bind(MAX_REVISIONS)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    emit(&state, doc.project_id, id).await;
    Ok(Json(json!({ "version": version })))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_document(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from documents where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    emit(&state, project_id, id).await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sharing {
    link_access: String,
}

async fn set_sharing(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<Sharing>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_document(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if !matches!(b.link_access.as_str(), "none" | "view" | "edit") {
        return Err(ApiError::validation(
            "linkAccess must be none, view or edit",
        ));
    }
    sqlx::query("update documents set link_access = $2 where id = $1")
        .bind(id)
        .bind(&b.link_access)
        .execute(&state.db)
        .await?;
    emit(&state, project_id, id).await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Revision {
    id: Uuid,
    version: i32,
    title: String,
    author_name: Option<String>,
    created_at: DateTime<Utc>,
}

async fn revisions(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Revision>>> {
    let project_id = access::project_of_document(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(
        sqlx::query_as("select r.id, r.version, r.title, u.name as author_name, r.created_at from document_revisions r left join users u on u.id = r.author_id where r.document_id = $1 order by r.version desc")
            .bind(id)
            .fetch_all(&state.db)
            .await?,
    ))
}

async fn revision(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, rev_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_document(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let (version, title, content): (i32, String, Value) = sqlx::query_as(
        "select version, title, content from document_revisions where id = $1 and document_id = $2",
    )
    .bind(rev_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(ApiError::not_found)?;
    Ok(Json(
        json!({ "id": rev_id, "version": version, "title": title, "content": content }),
    ))
}

async fn restore(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, rev_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_document(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let (title, content): (String, Value) = sqlx::query_as(
        "select title, content from document_revisions where id = $1 and document_id = $2",
    )
    .bind(rev_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(ApiError::not_found)?;
    // Se conserva el estado actual como revisión antes de volver atrás.
    sqlx::query("insert into document_revisions (document_id, version, title, content, author_id) select id, version, title, content, updated_by from documents where id = $1 on conflict do nothing")
        .bind(id)
        .execute(&state.db)
        .await?;
    // El markdown se regenera cuando el editor vuelva a guardar; mientras, queda el anterior.
    let (version,): (i32,) = sqlx::query_as("update documents set title = $2, content = $3, version = version + 1, updated_by = $4, updated_at = now() where id = $1 returning version")
        .bind(id)
        .bind(title)
        .bind(content)
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    emit(&state, project_id, id).await;
    Ok(Json(json!({ "version": version })))
}

async fn upload_asset(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let (_, _, can_edit) = doc_access(&state, &user, id).await?;
    if !can_edit {
        return Err(ApiError::forbidden("You cannot edit this document"));
    }
    let field = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
        .ok_or_else(|| ApiError::bad_request("No file"))?;
    let mime = field.content_type().unwrap_or("").to_string();
    if !matches!(
        mime.as_str(),
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    ) {
        return Err(ApiError::validation("Only png, jpeg, gif and webp images"));
    }
    let filename = field
        .file_name()
        .unwrap_or("image")
        .chars()
        .take(200)
        .collect::<String>();
    let data = field
        .bytes()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    if data.is_empty() || data.len() > MAX_ASSET_BYTES {
        return Err(ApiError::new(
            axum::http::StatusCode::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "Images can be up to 8 MB",
        ));
    }
    let (asset_id,): (Uuid,) = sqlx::query_as("insert into document_assets (document_id, filename, mime_type, data) values ($1,$2,$3,$4) returning id")
        .bind(id)
        .bind(filename)
        .bind(mime)
        .bind(data.to_vec())
        .fetch_one(&state.db)
        .await?;
    Ok(Json(
        json!({ "id": asset_id, "url": format!("/api/document-assets/{asset_id}") }),
    ))
}

async fn get_asset(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let (doc_id, mime, data): (Uuid, String, Vec<u8>) =
        sqlx::query_as("select document_id, mime_type, data from document_assets where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(ApiError::not_found)?;
    doc_access(&state, &user, doc_id).await?;
    let mut res = Response::new(Body::from(data));
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok(res)
}

async fn link_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((task_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_task(&state.db, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if access::project_of_document(&state.db, doc_id).await? != project_id {
        return Err(ApiError::validation("The document is in another project"));
    }
    sqlx::query(
        "insert into task_documents (task_id, document_id) values ($1,$2) on conflict do nothing",
    )
    .bind(task_id)
    .bind(doc_id)
    .execute(&state.db)
    .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn unlink_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path((task_id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_task(&state.db, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from task_documents where task_id = $1 and document_id = $2")
        .bind(task_id)
        .bind(doc_id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct LinkedDocument {
    id: Uuid,
    title: String,
    workspace_id: Uuid,
    updated_at: DateTime<Utc>,
}

async fn linked_documents(state: &AppState, task_id: Uuid) -> ApiResult<Vec<LinkedDocument>> {
    Ok(sqlx::query_as(
        "select d.id, d.title, d.workspace_id, d.updated_at from task_documents td join documents d on d.id = td.document_id where td.task_id = $1 order by d.title",
    )
    .bind(task_id)
    .fetch_all(&state.db)
    .await?)
}

async fn task_documents(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
) -> ApiResult<Json<Vec<LinkedDocument>>> {
    let project_id = access::project_of_task(&state.db, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(linked_documents(&state, task_id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkBody {
    document_id: Uuid,
}

async fn link_task_body(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
    Json(b): Json<LinkBody>,
) -> ApiResult<Json<Vec<LinkedDocument>>> {
    let _ = link_task(State(state.clone()), user, Path((task_id, b.document_id))).await?;
    Ok(Json(linked_documents(&state, task_id).await?))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/projects/{project_id}/documents", get(list).post(create))
        .route("/documents/{id}", get(get_one).put(save).delete(remove))
        .route("/documents/{id}/sharing", put(set_sharing))
        .route("/documents/{id}/revisions", get(revisions))
        .route("/documents/{id}/revisions/{rev_id}", get(revision))
        .route("/documents/{id}/revisions/{rev_id}/restore", post(restore))
        .route("/documents/{id}/assets", post(upload_asset))
        .route("/document-assets/{id}", get(get_asset))
        .route(
            "/tasks/{task_id}/documents",
            get(task_documents).post(link_task_body),
        )
        .route(
            "/tasks/{task_id}/documents/{doc_id}",
            put(link_task).delete(unlink_task),
        )
}
