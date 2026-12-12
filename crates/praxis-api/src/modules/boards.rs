//! Tableros y columnas.

use axum::{
    extract::{Path, State},
    routing::{get, patch, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

pub const COLORS: [&str; 6] = ["primary", "accent", "info", "warning", "error", "success"];

pub fn check_color(color: &str) -> ApiResult<()> {
    if COLORS.contains(&color) {
        Ok(())
    } else {
        Err(ApiError::validation(format!(
            "Color must be one of: {}",
            COLORS.join(", ")
        )))
    }
}

#[derive(Serialize, sqlx::FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: Uuid,
    pub board_id: Uuid,
    pub name: String,
    #[serde(rename = "order")]
    pub position: f64,
    pub color: String,
    pub is_done: bool,
    pub wip_limit: Option<i32>,
}

#[derive(sqlx::FromRow)]
pub struct BoardRow {
    pub id: Uuid,
    project_id: Uuid,
    workspace_id: Uuid,
    name: String,
    position: f64,
    scrum_enabled: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    id: Uuid,
    project_id: Uuid,
    pub workspace_id: Uuid,
    name: String,
    position: f64,
    scrum_enabled: bool,
    columns: Vec<Column>,
}

pub async fn columns_of(state: &AppState, board_ids: &[Uuid]) -> ApiResult<Vec<Column>> {
    Ok(sqlx::query_as(
        "select id, board_id, name, position, color, is_done, wip_limit from board_columns
         where board_id = any($1) order by position",
    )
    .bind(board_ids)
    .fetch_all(&state.db)
    .await?)
}

pub fn assemble(boards: Vec<BoardRow>, columns: Vec<Column>) -> Vec<BoardView> {
    boards
        .into_iter()
        .map(|b| BoardView {
            columns: columns
                .iter()
                .filter(|c| c.board_id == b.id)
                .cloned()
                .collect(),
            id: b.id,
            project_id: b.project_id,
            workspace_id: b.workspace_id,
            name: b.name,
            position: b.position,
            scrum_enabled: b.scrum_enabled,
        })
        .collect()
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<BoardView>>> {
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let boards: Vec<BoardRow> = sqlx::query_as("select id, project_id, workspace_id, name, position, scrum_enabled from boards where project_id = $1 order by position, created_at")
        .bind(project_id)
        .fetch_all(&state.db)
        .await?;
    let ids: Vec<Uuid> = boards.iter().map(|b| b.id).collect();
    let cols = columns_of(&state, &ids).await?;
    Ok(Json(assemble(boards, cols)))
}

async fn board_view(state: &AppState, id: Uuid) -> ApiResult<BoardView> {
    let board: BoardRow = sqlx::query_as("select id, project_id, workspace_id, name, position, scrum_enabled from boards where id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    let cols = columns_of(state, &[id]).await?;
    Ok(assemble(vec![board], cols).remove(0))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BoardView>> {
    let project_id = access::project_of_board(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(board_view(&state, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBoard {
    name: String,
    workspace_id: Option<Uuid>,
}

fn board_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(ApiError::validation("Name must be 1-60 characters"));
    }
    Ok(n.to_string())
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(b): Json<CreateBoard>,
) -> ApiResult<Json<BoardView>> {
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = board_name(&b.name)?;
    let workspace_id =
        crate::modules::workspaces::resolve(&state, user.id, project_id, b.workspace_id, "BOARDS")
            .await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into boards (project_id, workspace_id, name, position) values ($1, $2, $3, coalesce((select max(position) + 1 from boards where project_id = $1), 0)) returning id",
    )
    .bind(project_id)
    .bind(workspace_id)
    .bind(&name)
    .fetch_one(&state.db)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => ApiError::conflict("BOARD_NAME_TAKEN", "A board with that name already exists"),
        other => other.into(),
    })?;
    let (_, col_names) = crate::modules::projects::default_names(
        &crate::modules::projects::user_locale(&state.db, user.id).await,
    );
    for (i, (_, color, done)) in crate::modules::projects::DEFAULT_COLUMNS.iter().enumerate() {
        sqlx::query("insert into board_columns (board_id, name, position, color, is_done) values ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(col_names[i])
            .bind((i + 1) as f64 * 1024.0)
            .bind(color)
            .bind(done)
            .execute(&state.db)
            .await?;
    }
    notify_board(&state, project_id, id).await;
    Ok(Json(board_view(&state, id).await?))
}

/// `POST /workspaces/{id}/boards`: crea el tablero dentro de ese espacio (la web crea desde el espacio).
async fn create_in_workspace(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(mut b): Json<CreateBoard>,
) -> ApiResult<Json<BoardView>> {
    let row: Option<(Uuid,)> = sqlx::query_as("select project_id from workspaces where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let project_id = row.ok_or_else(ApiError::not_found)?.0;
    b.workspace_id = Some(id);
    create(State(state), user, Path(project_id), Json(b)).await
}

pub async fn notify_board(state: &AppState, project_id: Uuid, board_id: Uuid) {
    state.events.emit(
        "board.updated",
        json!({ "projectId": project_id, "boardId": board_id }),
        access::project_audience(&state.db, project_id).await,
    );
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateBoard {
    name: Option<String>,
    scrum_enabled: Option<bool>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateBoard>,
) -> ApiResult<Json<BoardView>> {
    let project_id = access::project_of_board(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = b.name.as_deref().map(board_name).transpose()?;
    if name.is_none() && b.scrum_enabled.is_none() {
        return Err(ApiError::bad_request("Nothing to change"));
    }
    // Apagar Scrum con un sprint activo dejaría tareas atadas a un sprint que ya no se ve.
    if b.scrum_enabled == Some(false) {
        let active: Option<(Uuid,)> =
            sqlx::query_as("select id from sprints where board_id = $1 and status = 'active'")
                .bind(id)
                .fetch_optional(&state.db)
                .await?;
        if active.is_some() {
            return Err(ApiError::conflict(
                "SPRINT_ACTIVE",
                "Close the active sprint before turning Scrum off",
            ));
        }
    }
    sqlx::query("update boards set name = coalesce($2, name), scrum_enabled = coalesce($3, scrum_enabled) where id = $1")
        .bind(id)
        .bind(name)
        .bind(b.scrum_enabled)
        .execute(&state.db)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => ApiError::conflict("BOARD_NAME_TAKEN", "A board with that name already exists"),
            other => other.into(),
        })?;
    notify_board(&state, project_id, id).await;
    Ok(Json(board_view(&state, id).await?))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_board(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Admin).await?;
    let (count,): (i64,) = sqlx::query_as("select count(*) from boards where project_id = $1")
        .bind(project_id)
        .fetch_one(&state.db)
        .await?;
    if count <= 1 {
        return Err(ApiError::conflict(
            "LAST_BOARD",
            "A project needs at least one board",
        ));
    }
    sqlx::query("delete from boards where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    notify_board(&state, project_id, id).await;
    Ok(Json(json!({ "ok": true })))
}

// --- Columnas -------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateColumn {
    name: String,
    color: Option<String>,
    is_done: Option<bool>,
    wip_limit: Option<i32>,
}

fn column_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 40 {
        return Err(ApiError::validation("Name must be 1-40 characters"));
    }
    Ok(n.to_string())
}

async fn add_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
    Json(b): Json<CreateColumn>,
) -> ApiResult<Json<Column>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = column_name(&b.name)?;
    let color = b.color.unwrap_or_else(|| "primary".into());
    check_color(&color)?;
    if b.wip_limit.is_some_and(|w| w < 1) {
        return Err(ApiError::validation("WIP limit must be at least 1"));
    }
    let col: Column = sqlx::query_as(
        "insert into board_columns (board_id, name, position, color, is_done, wip_limit)
         values ($1, $2, coalesce((select max(position) from board_columns where board_id = $1), 0) + 1024, $3, $4, $5)
         returning id, board_id, name, position, color, is_done, wip_limit",
    )
    .bind(board_id)
    .bind(name)
    .bind(color)
    .bind(b.is_done.unwrap_or(false))
    .bind(b.wip_limit)
    .fetch_one(&state.db)
    .await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(col))
}

fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateColumn {
    name: Option<String>,
    color: Option<String>,
    is_done: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    wip_limit: Option<Option<i32>>,
}

async fn column_board(state: &AppState, column_id: Uuid) -> ApiResult<(Uuid, Uuid)> {
    let r: Option<(Uuid, Uuid)> = sqlx::query_as("select c.board_id, b.project_id from board_columns c join boards b on b.id = c.board_id where c.id = $1")
        .bind(column_id)
        .fetch_optional(&state.db)
        .await?;
    r.ok_or_else(ApiError::not_found)
}

async fn update_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateColumn>,
) -> ApiResult<Json<Column>> {
    let (board_id, project_id) = column_board(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = b.name.as_deref().map(column_name).transpose()?;
    if let Some(c) = &b.color {
        check_color(c)?;
    }
    if let Some(Some(w)) = b.wip_limit {
        if w < 1 {
            return Err(ApiError::validation("WIP limit must be at least 1"));
        }
    }
    let col: Column = sqlx::query_as(
        "update board_columns set name = coalesce($2, name), color = coalesce($3, color), is_done = coalesce($4, is_done),
            wip_limit = case when $5 then $6 else wip_limit end
         where id = $1 returning id, board_id, name, position, color, is_done, wip_limit",
    )
    .bind(id)
    .bind(name)
    .bind(b.color)
    .bind(b.is_done)
    .bind(b.wip_limit.is_some())
    .bind(b.wip_limit.flatten())
    .fetch_one(&state.db)
    .await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(col))
}

async fn remove_column(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (board_id, project_id) = column_board(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let (cols,): (i64,) = sqlx::query_as("select count(*) from board_columns where board_id = $1")
        .bind(board_id)
        .fetch_one(&state.db)
        .await?;
    if cols <= 1 {
        return Err(ApiError::conflict(
            "LAST_COLUMN",
            "A board needs at least one column",
        ));
    }
    // Borrar una columna se lleva sus tareas (la interfaz avisa de cuántas son).
    let removed = sqlx::query("delete from tasks where column_id = $1")
        .bind(id)
        .execute(&state.db)
        .await?
        .rows_affected();
    sqlx::query("delete from board_columns where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(json!({ "ok": true, "removedTasks": removed })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reorder {
    column_ids: Vec<Uuid>,
}

async fn reorder_columns(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
    Json(b): Json<Reorder>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let (existing,): (i64,) =
        sqlx::query_as("select count(*) from board_columns where board_id = $1")
            .bind(board_id)
            .fetch_one(&state.db)
            .await?;
    if existing as usize != b.column_ids.len() {
        return Err(ApiError::validation(
            "columnIds must list every column of the board",
        ));
    }
    let mut tx = state.db.begin().await?;
    for (i, id) in b.column_ids.iter().enumerate() {
        let res =
            sqlx::query("update board_columns set position = $3 where id = $1 and board_id = $2")
                .bind(id)
                .bind(board_id)
                .bind((i + 1) as f64 * 1024.0)
                .execute(&mut *tx)
                .await?;
        if res.rows_affected() == 0 {
            return Err(ApiError::validation(
                "A column does not belong to this board",
            ));
        }
    }
    tx.commit().await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/projects/{project_id}/boards", get(list).post(create))
        .route("/workspaces/{id}/boards", post(create_in_workspace))
        .route("/boards/{id}", get(get_one).patch(update).delete(remove))
        .route("/boards/{board_id}/columns", post(add_column))
        .route("/boards/{board_id}/columns/reorder", post(reorder_columns))
        .route("/columns/{id}", patch(update_column).delete(remove_column))
}
