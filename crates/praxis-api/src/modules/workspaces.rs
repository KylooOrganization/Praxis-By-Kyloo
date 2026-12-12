//! Espacios de un proyecto y permisos efectivos de quien mira.
//!
//! Un espacio agrupa lo que un proyecto trabaja: tableros (`BOARDS`) o documentos (`DOCUMENTS`),
//! nunca los dos. Los tableros y documentos se pueden crear sin indicar espacio: caen en el primero
//! de su clase, que se crea si no existe.

use axum::{
    extract::{Path, State},
    routing::{get, patch},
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
    modules::boards::{assemble, columns_of, BoardRow, BoardView},
    state::AppState,
};

#[derive(sqlx::FromRow)]
struct WorkspaceRow {
    id: Uuid,
    project_id: Uuid,
    name: String,
    kind: String,
    position: f64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct DocumentRef {
    id: Uuid,
    title: String,
    workspace_id: Uuid,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceView {
    id: Uuid,
    project_id: Uuid,
    name: String,
    kind: String,
    position: f64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    boards: Vec<BoardView>,
    documents: Vec<DocumentRef>,
}

fn valid_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(ApiError::validation("Name must be 1-60 characters"));
    }
    Ok(n.to_string())
}

fn valid_kind(kind: &str) -> ApiResult<&'static str> {
    match kind {
        "BOARDS" => Ok("BOARDS"),
        "DOCUMENTS" => Ok("DOCUMENTS"),
        _ => Err(ApiError::validation("Kind must be BOARDS or DOCUMENTS")),
    }
}

/// El espacio de ese proyecto y clase: el indicado (comprobando que es suyo) o el primero, que se
/// crea si todavía no hay ninguno. Los nombres por defecto siguen el idioma de quien lo pide.
pub async fn resolve(
    state: &AppState,
    user_id: Uuid,
    project_id: Uuid,
    wanted: Option<Uuid>,
    kind: &str,
) -> ApiResult<Uuid> {
    if let Some(id) = wanted {
        let ok: Option<(String,)> =
            sqlx::query_as("select kind from workspaces where id = $1 and project_id = $2")
                .bind(id)
                .bind(project_id)
                .fetch_optional(&state.db)
                .await?;
        return match ok {
            Some((k,)) if k == kind => Ok(id),
            Some(_) => Err(ApiError::validation(
                "That workspace holds a different kind of content",
            )),
            None => Err(ApiError::validation("Unknown workspace")),
        };
    }
    ensure_default(state, user_id, project_id, kind).await
}

pub async fn ensure_default(
    state: &AppState,
    user_id: Uuid,
    project_id: Uuid,
    kind: &str,
) -> ApiResult<Uuid> {
    let first: Option<(Uuid,)> = sqlx::query_as("select id from workspaces where project_id = $1 and kind = $2 order by position, created_at limit 1")
        .bind(project_id)
        .bind(kind)
        .fetch_optional(&state.db)
        .await?;
    if let Some((id,)) = first {
        return Ok(id);
    }
    let es = crate::modules::projects::user_locale(&state.db, user_id)
        .await
        .starts_with("es");
    let name = match (kind, es) {
        ("BOARDS", _) => "General",
        ("DOCUMENTS", true) => "Documentos",
        _ => "Documents",
    };
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into workspaces (project_id, name, kind, position) values ($1, $2, $3, coalesce((select max(position) + 1 from workspaces where project_id = $1), 0)) returning id",
    )
    .bind(project_id)
    .bind(&name)
    .bind(kind)
    .fetch_one(&state.db)
    .await?;
    Ok(id)
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<WorkspaceView>>> {
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let spaces: Vec<WorkspaceRow> = sqlx::query_as("select id, project_id, name, kind, position, created_at, updated_at from workspaces where project_id = $1 order by position, created_at")
        .bind(project_id)
        .fetch_all(&state.db)
        .await?;
    let boards: Vec<BoardRow> = sqlx::query_as("select id, project_id, workspace_id, name, position, scrum_enabled from boards where project_id = $1 order by position, created_at")
        .bind(project_id)
        .fetch_all(&state.db)
        .await?;
    let ids: Vec<Uuid> = boards.iter().map(|b| b.id).collect();
    let views = assemble(boards, columns_of(&state, &ids).await?);
    let docs: Vec<DocumentRef> = sqlx::query_as("select id, title, workspace_id, updated_at from documents where project_id = $1 order by updated_at desc")
        .bind(project_id)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(
        spaces
            .into_iter()
            .map(|w| WorkspaceView {
                boards: views
                    .iter()
                    .filter(|b| b.workspace_id == w.id)
                    .cloned()
                    .collect(),
                documents: docs
                    .iter()
                    .filter(|d| d.workspace_id == w.id)
                    .map(|d| DocumentRef {
                        id: d.id,
                        title: d.title.clone(),
                        workspace_id: d.workspace_id,
                        updated_at: d.updated_at,
                    })
                    .collect(),
                id: w.id,
                project_id: w.project_id,
                name: w.name,
                kind: w.kind,
                position: w.position,
                created_at: w.created_at,
                updated_at: w.updated_at,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct NewWorkspace {
    name: String,
    kind: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(b): Json<NewWorkspace>,
) -> ApiResult<Json<Value>> {
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = valid_name(&b.name)?;
    let kind = valid_kind(b.kind.as_deref().unwrap_or("BOARDS"))?;
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into workspaces (project_id, name, kind, position) values ($1, $2, $3, coalesce((select max(position) + 1 from workspaces where project_id = $1), 0)) returning id",
    )
    .bind(project_id)
    .bind(&name)
    .bind(kind)
    .fetch_one(&state.db)
    .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(Json(
        json!({ "id": id, "name": name, "kind": kind, "projectId": project_id }),
    ))
}

async fn project_of(state: &AppState, id: Uuid) -> ApiResult<Uuid> {
    let row: Option<(Uuid,)> = sqlx::query_as("select project_id from workspaces where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    row.map(|r| r.0).ok_or_else(ApiError::not_found)
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<WorkspaceView>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let row: WorkspaceRow = sqlx::query_as("select id, project_id, name, kind, position, created_at, updated_at from workspaces where id = $1").bind(id).fetch_one(&state.db).await?;
    Ok(Json(WorkspaceView {
        id: row.id,
        project_id: row.project_id,
        name: row.name,
        kind: row.kind,
        position: row.position,
        created_at: row.created_at,
        updated_at: row.updated_at,
        boards: vec![],
        documents: vec![],
    }))
}

#[derive(Deserialize)]
struct RenameWorkspace {
    name: String,
}

async fn rename(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<RenameWorkspace>,
) -> ApiResult<Json<Value>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("update workspaces set name = $2, updated_at = now() where id = $1")
        .bind(id)
        .bind(valid_name(&b.name)?)
        .execute(&state.db)
        .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(Json(json!({ "ok": true })))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Admin).await?;
    sqlx::query("delete from workspaces where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(Json(json!({ "ok": true })))
}

/// Qué puede hacer quien mira en este proyecto. Es la única fuente: la pantalla apaga los botones
/// con esto en vez de intentar la acción y reaccionar al 403.
async fn my_permissions(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let a = access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let (creator,): (Option<Uuid>,) =
        sqlx::query_as("select created_by from projects where id = $1")
            .bind(project_id)
            .fetch_one(&state.db)
            .await?;
    let writable = !a.archived;
    let at = |min: Role| writable && a.role >= min;
    let permissions = json!({
        "canViewProject": true,
        "canComment": at(Role::Commenter),
        "canCreateTask": at(Role::Editor),
        "canMoveTask": at(Role::Editor),
        "canEditTask": at(Role::Editor),
        "canDeleteTask": at(Role::Editor),
        "canCreateBoard": at(Role::Editor),
        "canEditBoard": at(Role::Editor),
        "canDeleteBoard": at(Role::Admin),
        "canCreateColumn": at(Role::Editor),
        "canEditColumn": at(Role::Editor),
        "canDeleteColumn": at(Role::Editor),
        "canManageLabels": at(Role::Editor),
        "canManageSprint": at(Role::Editor),
        "canEditDocuments": at(Role::Editor),
        "canManageMembers": at(Role::Admin),
        "canEditProject": at(Role::Admin),
        "canDeleteProject": a.role >= Role::Admin,
        "canManageRoles": false,
        "canManageAutomations": false,
        "canManageIntegrations": false,
        "canViewReports": false,
    });
    Ok(Json(json!({
        "isOwner": creator == Some(user.id),
        "role": a.role.as_str(),
        "archived": a.archived,
        "permissions": permissions,
    })))
}

// --- Documentos de un espacio -----------------------------------------------------------------
//
// La pantalla trabaja con «los documentos de este espacio»; el almacén es el de `documents`.

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct SpaceDocument {
    id: Uuid,
    title: String,
    workspace_id: Uuid,
    project_id: Uuid,
    updated_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
    updated_by: Option<Uuid>,
}

const DOCUMENT_COLUMNS: &str =
    "id, title, workspace_id, project_id, updated_at, created_at, created_by, updated_by";

async fn list_documents(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<SpaceDocument>>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(
        sqlx::query_as(&format!("select {DOCUMENT_COLUMNS} from documents where workspace_id = $1 order by updated_at desc"))
            .bind(id)
            .fetch_all(&state.db)
            .await?,
    ))
}

#[derive(Deserialize)]
struct NewSpaceDocument {
    title: Option<String>,
}

async fn create_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<NewSpaceDocument>,
) -> ApiResult<Json<SpaceDocument>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let (kind,): (String,) = sqlx::query_as("select kind from workspaces where id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    if kind != "DOCUMENTS" {
        return Err(ApiError::validation(
            "This workspace holds boards, not documents",
        ));
    }
    let title = b
        .title
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect::<String>();
    let doc: SpaceDocument = sqlx::query_as(&format!(
        "insert into documents (project_id, workspace_id, title, created_by, updated_by) values ($1,$2,$3,$4,$4) returning {DOCUMENT_COLUMNS}"
    ))
    .bind(project_id)
    .bind(id)
    .bind(title)
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(Json(doc))
}

async fn rename_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, doc_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<NewSpaceDocument>,
) -> ApiResult<Json<SpaceDocument>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let title = b
        .title
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect::<String>();
    let doc: Option<SpaceDocument> = sqlx::query_as(&format!(
        "update documents set title = $3, updated_by = $4, updated_at = now() where id = $2 and workspace_id = $1 returning {DOCUMENT_COLUMNS}"
    ))
    .bind(id)
    .bind(doc_id)
    .bind(title)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(doc.ok_or_else(ApiError::not_found)?))
}

async fn delete_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, doc_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    let project_id = project_of(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from documents where id = $2 and workspace_id = $1")
        .bind(id)
        .bind(doc_id)
        .execute(&state.db)
        .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/projects/{project_id}/workspaces", get(list).post(create))
        .route(
            "/workspaces/{id}",
            get(get_one).patch(rename).delete(remove),
        )
        .route(
            "/workspaces/{id}/documents",
            get(list_documents).post(create_document),
        )
        .route(
            "/workspaces/{id}/documents/{doc_id}",
            patch(rename_document).delete(delete_document),
        )
        .route("/projects/{project_id}/permissions/me", get(my_permissions))
}
