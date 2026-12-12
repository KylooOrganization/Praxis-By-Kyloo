//! Lo que cuelga de una tarea: checklist, comentarios, etiquetas, enlaces, campos personalizados y adjuntos.

use axum::{
    body::Body,
    extract::{Multipart, Path, State},
    http::{header, HeaderValue},
    response::Response,
    routing::{get, patch, post, put},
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
    modules::{
        boards::check_color,
        notifications::notify,
        tasks::{double_option, emit_task, log_event, task_view},
    },
    state::AppState,
};

const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;

async fn task_project(state: &AppState, task_id: Uuid) -> ApiResult<Uuid> {
    access::project_of_task(&state.db, task_id).await
}

async fn touch(state: &AppState, task_id: Uuid, project_id: Uuid) {
    let _ = sqlx::query("update tasks set updated_at = now() where id = $1")
        .bind(task_id)
        .execute(&state.db)
        .await;
    if let Ok(t) = task_view(&state.db, task_id).await {
        emit_task(state, project_id, t.board_id, task_id, "task.updated").await;
    }
}

// --- Checklist ------------------------------------------------------------------------------

#[derive(Deserialize)]
struct NewItem {
    text: String,
}

fn item_text(t: &str) -> ApiResult<String> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 300 {
        return Err(ApiError::validation("Text must be 1-300 characters"));
    }
    Ok(t.to_string())
}

/// El paso de checklist con la forma que lee la pantalla.
async fn item_json(state: &AppState, id: Uuid) -> ApiResult<Value> {
    let (task_id, text, done, position): (Uuid, String, bool, f64) =
        sqlx::query_as("select task_id, text, done, position from checklist_items where id = $1")
            .bind(id)
            .fetch_one(&state.db)
            .await?;
    Ok(json!({ "id": id, "taskId": task_id, "text": text, "completed": done, "order": position }))
}

async fn add_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
    Json(b): Json<NewItem>,
) -> ApiResult<Json<Value>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let text = item_text(&b.text)?;
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into checklist_items (task_id, text, position) values ($1, $2, coalesce((select max(position) from checklist_items where task_id = $1), 0) + 1024) returning id",
    )
    .bind(task_id)
    .bind(text)
    .fetch_one(&state.db)
    .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(item_json(&state, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateItem {
    text: Option<String>,
    done: Option<bool>,
}

/// Invierte el estado del paso. Es lo que hace un clic sobre la casilla.
async fn toggle_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let row: Option<(Uuid,)> = sqlx::query_as("select task_id from checklist_items where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let (task_id,) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("update checklist_items set done = not done where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(item_json(&state, id).await?))
}

async fn update_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateItem>,
) -> ApiResult<Json<Value>> {
    let row: Option<(Uuid,)> = sqlx::query_as("select task_id from checklist_items where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let (task_id,) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let text = b.text.as_deref().map(item_text).transpose()?;
    sqlx::query("update checklist_items set text = coalesce($2, text), done = coalesce($3, done) where id = $1")
        .bind(id)
        .bind(text)
        .bind(b.done)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(item_json(&state, id).await?))
}

async fn remove_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let row: Option<(Uuid,)> = sqlx::query_as("select task_id from checklist_items where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let (task_id,) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from checklist_items where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(json!({ "ok": true })))
}

// --- Comentarios ----------------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Comment {
    id: Uuid,
    task_id: Uuid,
    author_id: Option<Uuid>,
    body: String,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
}

async fn list_comments(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let rows: Vec<Comment> = sqlx::query_as("select id, task_id, author_id, body, created_at, edited_at from task_comments where task_id = $1 order by created_at")
        .bind(task_id)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(json!({ "items": rows })))
}

#[derive(Deserialize)]
struct NewComment {
    body: String,
}

fn comment_body(b: &str) -> ApiResult<String> {
    let b = b.trim();
    if b.is_empty() || b.chars().count() > 5000 {
        return Err(ApiError::validation("Comment must be 1-5000 characters"));
    }
    Ok(b.to_string())
}

async fn add_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
    Json(b): Json<NewComment>,
) -> ApiResult<Json<Comment>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Commenter).await?;
    let body = comment_body(&b.body)?;
    let c: Comment = sqlx::query_as("insert into task_comments (task_id, author_id, body) values ($1,$2,$3) returning id, task_id, author_id, body, created_at, edited_at")
        .bind(task_id)
        .bind(user.id)
        .bind(body)
        .fetch_one(&state.db)
        .await?;
    let task = task_view(&state.db, task_id).await?;
    log_event(
        &state.db,
        &task,
        "commented",
        Some(user.id),
        json!({ "commentId": c.id }),
    )
    .await;
    let mut who: Vec<Uuid> = task.assignee_ids.0.clone();
    if let Some(r) = task.reporter_id {
        who.push(r);
    }
    who.sort();
    who.dedup();
    for u in who.into_iter().filter(|u| *u != user.id) {
        notify(&state, u, "task.commented", json!({ "taskId": task_id, "projectId": project_id, "title": task.title, "actorId": user.id })).await;
    }
    emit_task(&state, project_id, task.board_id, task_id, "task.updated").await;
    Ok(Json(c))
}

async fn edit_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<NewComment>,
) -> ApiResult<Json<Comment>> {
    let row: Option<(Uuid, Option<Uuid>)> =
        sqlx::query_as("select task_id, author_id from task_comments where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let (task_id, author) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Commenter).await?;
    if author != Some(user.id) {
        return Err(ApiError::forbidden("Only the author can edit a comment"));
    }
    sqlx::query("update task_comments set body = $2, edited_at = now() where id = $1")
        .bind(id)
        .bind(comment_body(&b.body)?)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(sqlx::query_as("select id, task_id, author_id, body, created_at, edited_at from task_comments where id = $1").bind(id).fetch_one(&state.db).await?))
}

async fn delete_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let row: Option<(Uuid, Option<Uuid>)> =
        sqlx::query_as("select task_id, author_id from task_comments where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let (task_id, author) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    let a = access::require(&state.db, &user, project_id, Role::Commenter).await?;
    if author != Some(user.id) && a.role < Role::Admin {
        return Err(ApiError::forbidden(
            "Only the author or a project admin can delete a comment",
        ));
    }
    sqlx::query("delete from task_comments where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(json!({ "ok": true })))
}

// --- Etiquetas ------------------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Label {
    id: Uuid,
    project_id: Uuid,
    name: String,
    color: String,
    created_at: DateTime<Utc>,
}

async fn list_labels(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Label>>> {
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(sqlx::query_as("select id, project_id, name, color, created_at from labels where project_id = $1 order by lower(name)").bind(project_id).fetch_all(&state.db).await?))
}

#[derive(Deserialize)]
struct NewLabel {
    name: String,
    color: String,
}

fn label_name(n: &str) -> ApiResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 30 {
        return Err(ApiError::validation("Name must be 1-30 characters"));
    }
    Ok(n.to_string())
}

fn dup_label(e: sqlx::Error) -> ApiError {
    match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => {
            ApiError::conflict("LABEL_NAME_TAKEN", "A label with that name already exists")
        }
        other => other.into(),
    }
}

async fn create_label(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(b): Json<NewLabel>,
) -> ApiResult<Json<Label>> {
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    check_color(&b.color)?;
    let l = sqlx::query_as("insert into labels (project_id, name, color) values ($1,$2,$3) returning id, project_id, name, color, created_at")
        .bind(project_id)
        .bind(label_name(&b.name)?)
        .bind(&b.color)
        .fetch_one(&state.db)
        .await
        .map_err(dup_label)?;
    Ok(Json(l))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditLabel {
    name: Option<String>,
    color: Option<String>,
}

async fn edit_label(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<EditLabel>,
) -> ApiResult<Json<Label>> {
    let (project_id,): (Uuid,) = sqlx::query_as("select project_id from labels where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if let Some(c) = &b.color {
        check_color(c)?;
    }
    let name = b.name.as_deref().map(label_name).transpose()?;
    let l = sqlx::query_as("update labels set name = coalesce($2, name), color = coalesce($3, color) where id = $1 returning id, project_id, name, color, created_at")
        .bind(id)
        .bind(name)
        .bind(b.color)
        .fetch_one(&state.db)
        .await
        .map_err(dup_label)?;
    Ok(Json(l))
}

async fn delete_label(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (project_id,): (Uuid,) = sqlx::query_as("select project_id from labels where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from labels where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

// --- Enlaces --------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewLink {
    /// Sin `kind` es un enlace web (lo que manda la interfaz); `blocks`/`relates`/`duplicates` relacionan tareas.
    kind: Option<String>,
    url: Option<String>,
    title: Option<String>,
    target_task_id: Option<Uuid>,
}

async fn add_link(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
    Json(b): Json<NewLink>,
) -> ApiResult<Json<Value>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let kind = b.kind.clone().unwrap_or_else(|| "url".to_string());
    match kind.as_str() {
        "url" => {
            let url = b.url.as_deref().unwrap_or("");
            if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 2000 {
                return Err(ApiError::validation("A valid http(s) url is required"));
            }
        }
        "blocks" | "relates" | "duplicates" => {
            let target = b
                .target_task_id
                .ok_or_else(|| ApiError::validation("targetTaskId is required"))?;
            if target == task_id {
                return Err(ApiError::validation("A task cannot link to itself"));
            }
            if access::project_of_task(&state.db, target).await? != project_id {
                return Err(ApiError::validation(
                    "Both tasks must be in the same project",
                ));
            }
        }
        _ => return Err(ApiError::validation("Unknown link kind")),
    }
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into task_links (task_id, kind, url, title, target_task, created_by) values ($1,$2,$3,$4,$5,$6) returning id",
    )
    .bind(task_id)
    .bind(&kind)
    .bind(if kind == "url" { b.url.clone() } else { None })
    .bind(b.title.clone())
    .bind(if kind == "url" { None } else { b.target_task_id })
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(
        json!({ "id": id, "taskId": task_id, "url": b.url.unwrap_or_default(), "title": b.title, "addedBy": user.id, "createdAt": chrono::Utc::now() }),
    ))
}

async fn delete_link(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (task_id,): (Uuid,) = sqlx::query_as("select task_id from task_links where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from task_links where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(json!({ "ok": true })))
}

// --- Campos personalizados ------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct Field {
    id: Uuid,
    project_id: Uuid,
    name: String,
    field_type: String,
    options: Value,
    show_on_card: bool,
    position: f64,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

/// La forma que lee la pantalla: tipo en mayúsculas, `order` y opciones con id y color.
impl Serialize for Field {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        json!({
            "id": self.id, "projectId": self.project_id, "name": self.name, "type": self.field_type.to_uppercase(),
            "options": self.options, "showOnCard": self.show_on_card, "order": self.position,
            "createdAt": self.created_at, "updatedAt": self.updated_at,
        })
        .serialize(s)
    }
}

const FIELD_COLS: &str =
    "id, project_id, name, field_type, options, show_on_card, position, created_at, updated_at";
const FIELD_TYPES: [&str; 8] = [
    "text",
    "number",
    "date",
    "select",
    "multi_select",
    "person",
    "checkbox",
    "url",
];
const OPTION_COLORS: [&str; 8] = [
    "gray", "red", "orange", "yellow", "green", "blue", "purple", "pink",
];

async fn list_fields(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Field>>> {
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    Ok(Json(
        sqlx::query_as(&format!(
            "select {FIELD_COLS} from custom_fields where project_id = $1 order by position, name"
        ))
        .bind(project_id)
        .fetch_all(&state.db)
        .await?,
    ))
}

/// Una opción de selección: se acepta como texto suelto (comodidad para integraciones) o como objeto.
#[derive(Deserialize)]
#[serde(untagged)]
enum OptionIn {
    Name(String),
    Full {
        id: Option<String>,
        name: String,
        color: Option<String>,
    },
}

/// Normaliza las opciones: cada una con `id` estable y un color de la paleta.
fn normalize_options(options: Vec<OptionIn>) -> ApiResult<Value> {
    let mut out = Vec::new();
    for (i, o) in options.into_iter().enumerate() {
        let (id, name, color) = match o {
            OptionIn::Name(n) => (None, n, None),
            OptionIn::Full { id, name, color } => (id, name, color),
        };
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(ApiError::validation("Options must be 1-40 characters"));
        }
        let color = color
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| OPTION_COLORS[i % OPTION_COLORS.len()].to_string());
        out.push(json!({ "id": id.unwrap_or_else(|| Uuid::now_v7().to_string()), "name": name, "color": color }));
    }
    Ok(Value::Array(out))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewField {
    name: String,
    #[serde(alias = "fieldType")]
    r#type: String,
    options: Option<Vec<OptionIn>>,
    show_on_card: Option<bool>,
}

fn field_name(n: &str) -> ApiResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 40 {
        return Err(ApiError::validation("Name must be 1-40 characters"));
    }
    Ok(n.to_string())
}

fn dup_field(e: sqlx::Error) -> ApiError {
    match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => {
            ApiError::conflict("FIELD_NAME_TAKEN", "A field with that name already exists")
        }
        other => other.into(),
    }
}

async fn create_field(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(b): Json<NewField>,
) -> ApiResult<Json<Field>> {
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let ft = b.r#type.to_lowercase();
    if !FIELD_TYPES.contains(&ft.as_str()) {
        return Err(ApiError::validation("Unknown field type"));
    }
    let needs_options = matches!(ft.as_str(), "select" | "multi_select");
    let options = b.options.unwrap_or_default();
    if needs_options && options.is_empty() {
        return Err(ApiError::validation(
            "Select fields need at least one option",
        ));
    }
    let options = if needs_options {
        normalize_options(options)?
    } else {
        json!([])
    };
    let f = sqlx::query_as(&format!(
        "insert into custom_fields (project_id, name, field_type, options, show_on_card, position)
         values ($1,$2,$3,$4,$5, coalesce((select max(position) from custom_fields where project_id = $1), 0) + 1)
         returning {FIELD_COLS}"
    ))
    .bind(project_id)
    .bind(field_name(&b.name)?)
    .bind(&ft)
    .bind(options)
    .bind(b.show_on_card.unwrap_or(false))
    .fetch_one(&state.db)
    .await
    .map_err(dup_field)?;
    Ok(Json(f))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditField {
    name: Option<String>,
    options: Option<Vec<OptionIn>>,
    show_on_card: Option<bool>,
    #[serde(alias = "position")]
    order: Option<f64>,
}

async fn edit_field(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<EditField>,
) -> ApiResult<Json<Field>> {
    let (project_id,): (Uuid,) =
        sqlx::query_as("select project_id from custom_fields where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(ApiError::not_found)?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let name = b.name.as_deref().map(field_name).transpose()?;
    let options = b.options.map(normalize_options).transpose()?;
    let f = sqlx::query_as(&format!(
        "update custom_fields set name = coalesce($2, name), options = coalesce($3, options),
            show_on_card = coalesce($4, show_on_card), position = coalesce($5, position), updated_at = now()
         where id = $1 returning {FIELD_COLS}"
    ))
    .bind(id)
    .bind(name)
    .bind(options)
    .bind(b.show_on_card)
    .bind(b.order)
    .fetch_one(&state.db)
    .await
    .map_err(dup_field)?;
    Ok(Json(f))
}

async fn edit_field_in_project(
    state: State<AppState>,
    user: AuthUser,
    Path((_, id)): Path<(Uuid, Uuid)>,
    body: Json<EditField>,
) -> ApiResult<Json<Field>> {
    edit_field(state, user, Path(id), body).await
}

async fn delete_field_in_project(
    state: State<AppState>,
    user: AuthUser,
    Path((_, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    delete_field(state, user, Path(id)).await
}

async fn delete_field(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (project_id,): (Uuid,) =
        sqlx::query_as("select project_id from custom_fields where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(ApiError::not_found)?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from custom_fields where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true, "success": true })))
}

#[derive(Deserialize)]
struct FieldValue {
    #[serde(default, deserialize_with = "double_option")]
    value: Option<Option<Value>>,
}

/// Comprueba que el valor tiene la forma del tipo del campo y lo normaliza: en las listas de
/// selección guarda el **id** de la opción, aunque llegue su nombre.
fn normalize_value(field_type: &str, options: &Value, v: &Value) -> Option<Value> {
    let opts: Vec<(&str, &str)> = options
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|o| Some((o.get("id")?.as_str()?, o.get("name")?.as_str()?)))
                .collect()
        })
        .unwrap_or_default();
    let opt_id = |s: &str| {
        opts.iter()
            .find(|(id, name)| *id == s || *name == s)
            .map(|(id, _)| json!(id))
    };
    match field_type {
        "text" => v
            .as_str()
            .filter(|s| s.chars().count() <= 2000)
            .map(|_| v.clone()),
        "number" => v.is_number().then(|| v.clone()),
        "date" => v
            .as_str()
            .filter(|s| {
                chrono::DateTime::parse_from_rfc3339(s).is_ok()
                    || chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
            })
            .map(|_| v.clone()),
        "select" => v.as_str().and_then(opt_id),
        "multi_select" => v
            .as_array()
            .and_then(|a| {
                a.iter()
                    .map(|x| x.as_str().and_then(opt_id))
                    .collect::<Option<Vec<_>>>()
            })
            .map(Value::Array),
        "person" => v
            .as_array()
            .filter(|a| {
                a.iter()
                    .all(|x| x.as_str().is_some_and(|s| s.parse::<Uuid>().is_ok()))
            })
            .map(|_| v.clone()),
        "checkbox" => v.is_boolean().then(|| v.clone()),
        "url" => v
            .as_str()
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(|_| v.clone()),
        _ => None,
    }
}

async fn set_field_value(
    State(state): State<AppState>,
    user: AuthUser,
    Path((task_id, field_id)): Path<(Uuid, Uuid)>,
    Json(b): Json<FieldValue>,
) -> ApiResult<Json<Value>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let f: Option<(String, Value)> = sqlx::query_as(
        "select field_type, options from custom_fields where id = $1 and project_id = $2",
    )
    .bind(field_id)
    .bind(project_id)
    .fetch_optional(&state.db)
    .await?;
    let (ft, options) =
        f.ok_or_else(|| ApiError::validation("The field does not belong to this project"))?;
    // Vacío (`null`, texto vacío o lista vacía) borra el valor.
    let value = b
        .value
        .flatten()
        .filter(|v| !(v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty())));
    match value {
        None => {
            sqlx::query("delete from task_field_values where task_id = $1 and field_id = $2")
                .bind(task_id)
                .bind(field_id)
                .execute(&state.db)
                .await?;
        }
        Some(v) => {
            let v = normalize_value(&ft, &options, &v)
                .ok_or_else(|| ApiError::validation("The value does not fit the field type"))?;
            sqlx::query("insert into task_field_values (task_id, field_id, value) values ($1,$2,$3) on conflict (task_id, field_id) do update set value = excluded.value")
                .bind(task_id)
                .bind(field_id)
                .bind(v)
                .execute(&state.db)
                .await?;
        }
    }
    touch(&state, task_id, project_id).await;
    Ok(Json(
        json!({ "ok": true, "taskId": task_id, "fieldId": field_id }),
    ))
}

// --- Adjuntos -------------------------------------------------------------------------------

async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(task_id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let field = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
        .ok_or_else(|| ApiError::bad_request("No file"))?;
    let filename = field
        .file_name()
        .unwrap_or("file")
        .chars()
        .take(200)
        .collect::<String>();
    let mime = field
        .content_type()
        .unwrap_or("application/octet-stream")
        .to_string();
    let data = field
        .bytes()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    if data.is_empty() || data.len() > MAX_ATTACHMENT_BYTES {
        return Err(ApiError::new(
            axum::http::StatusCode::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "Files can be up to 10 MB",
        ));
    }
    let mut tx = state.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as("insert into task_attachments (task_id, uploaded_by, filename, mime_type, size_bytes) values ($1,$2,$3,$4,$5) returning id")
        .bind(task_id)
        .bind(user.id)
        .bind(&filename)
        .bind(&mime)
        .bind(data.len() as i32)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("insert into task_attachment_blobs (attachment_id, data) values ($1,$2)")
        .bind(id)
        .bind(data.to_vec())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(json!({ "id": id, "filename": filename })))
}

async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let row: Option<(Uuid, String, String)> =
        sqlx::query_as("select task_id, filename, mime_type from task_attachments where id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let (task_id, filename, mime) = row.ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let (data,): (Vec<u8>,) =
        sqlx::query_as("select data from task_attachment_blobs where attachment_id = $1")
            .bind(id)
            .fetch_one(&state.db)
            .await?;
    // Los tipos activos se sirven como descarga: un HTML subido no debe ejecutarse en nuestro origen.
    let inline = mime.starts_with("image/") && mime != "image/svg+xml" || mime == "application/pdf";
    let disposition = format!(
        "{}; filename*=UTF-8''{}",
        if inline { "inline" } else { "attachment" },
        urlencode(&filename)
    );
    let mut res = Response::new(Body::from(data));
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition).unwrap_or(HeaderValue::from_static("attachment")),
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox"),
    );
    Ok(res)
}

pub fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn delete_attachment(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (task_id,): (Uuid,) = sqlx::query_as("select task_id from task_attachments where id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let project_id = task_project(&state, task_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    sqlx::query("delete from task_attachments where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    touch(&state, task_id, project_id).await;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tasks/{task_id}/checklist", post(add_item))
        .route("/checklist/{id}", patch(update_item).delete(remove_item))
        .route("/checklist/{id}/toggle", post(toggle_item))
        .route(
            "/tasks/{task_id}/comments",
            get(list_comments).post(add_comment),
        )
        .route("/comments/{id}", patch(edit_comment).delete(delete_comment))
        .route(
            "/projects/{project_id}/labels",
            get(list_labels).post(create_label),
        )
        .route("/labels/{id}", patch(edit_label).delete(delete_label))
        .route("/tasks/{task_id}/links", post(add_link))
        .route("/task-links/{id}", axum::routing::delete(delete_link))
        .route(
            "/projects/{project_id}/fields",
            get(list_fields).post(create_field),
        )
        .route("/fields/{id}", patch(edit_field).delete(delete_field))
        .route(
            "/projects/{project_id}/fields/{id}",
            patch(edit_field_in_project).delete(delete_field_in_project),
        )
        .route("/tasks/{task_id}/fields/{field_id}", put(set_field_value))
        .route("/tasks/{task_id}/attachments", post(upload))
        .route("/attachments/{id}", get(download).delete(delete_attachment))
}
