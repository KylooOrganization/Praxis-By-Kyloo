//! Tareas: listado por tablero, detalle, alta, edición, movimiento, borrado e historial.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{types::Json as SqlJson, PgPool};
use uuid::Uuid;

use crate::{
    access::{self, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    modules::notifications::notify,
    state::AppState,
};

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    pub id: Uuid,
    pub project_id: Uuid,
    pub board_id: Uuid,
    pub column_id: Uuid,
    pub sprint_id: Option<Uuid>,
    pub title: String,
    pub description: String,
    pub priority: String,
    pub position: f64,
    pub due_date: Option<DateTime<Utc>>,
    pub estimate: Option<i32>,
    pub reporter_id: Option<Uuid>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub assignee_ids: SqlJson<Vec<Uuid>>,
    pub label_ids: SqlJson<Vec<Uuid>>,
    pub checklist_total: i64,
    pub checklist_done: i64,
    pub comment_count: i64,
    pub attachment_count: i64,
    pub field_values: SqlJson<Value>,
    // --- Forma que lee la pantalla: lo anterior se conserva para el MCP y los agregados.
    /// Nombre de la columna en la que está.
    pub status: String,
    #[sqlx(rename = "position_order")]
    pub order: f64,
    pub estimate_points: Option<i32>,
    pub parent_task_id: Option<Uuid>,
    pub sprint_assigned_at: Option<DateTime<Utc>>,
    pub carry_over_count: i32,
    pub assignees: SqlJson<Value>,
    pub checklists: SqlJson<Value>,
    pub labels: SqlJson<Value>,
    pub comments: SqlJson<Value>,
    pub attachments: SqlJson<Value>,
    pub documents: SqlJson<Value>,
    pub links: SqlJson<Value>,
    pub subtasks: SqlJson<Value>,
}

pub const TASK_SELECT: &str = "select t.id, t.project_id, t.board_id, t.column_id, t.sprint_id, t.title, t.description,
    upper(t.priority) as priority, t.position, t.due_date, t.estimate, t.reporter_id, t.completed_at, t.created_at, t.updated_at,
    coalesce((select json_agg(a.user_id) from task_assignees a where a.task_id = t.id), '[]'::json) as assignee_ids,
    coalesce((select json_agg(l.label_id) from task_labels l where l.task_id = t.id), '[]'::json) as label_ids,
    (select count(*) from checklist_items c where c.task_id = t.id) as checklist_total,
    (select count(*) from checklist_items c where c.task_id = t.id and c.done) as checklist_done,
    (select count(*) from task_comments c where c.task_id = t.id) as comment_count,
    (select count(*) from task_attachments a where a.task_id = t.id) as attachment_count,
    coalesce((select json_agg(json_build_object('fieldId', v.field_id,
        'text', case when f.field_type in ('text','url','select') then v.value #>> '{}' end,
        'number', case when f.field_type = 'number' then (v.value #>> '{}')::float8 end,
        'date', case when f.field_type = 'date' then v.value #>> '{}' end,
        'bool', case when f.field_type = 'checkbox' then (v.value #>> '{}')::boolean end,
        'ids', case when f.field_type in ('multi_select','person') then v.value else '[]'::jsonb end))
        from task_field_values v join custom_fields f on f.id = v.field_id where v.task_id = t.id), '[]'::json) as field_values,
    (select c.name from board_columns c where c.id = t.column_id) as status,
    t.position as position_order,
    t.estimate as estimate_points,
    null::uuid as parent_task_id,
    null::timestamptz as sprint_assigned_at,
    0 as carry_over_count,
    coalesce((select json_agg(json_build_object('id', a.user_id, 'taskId', a.task_id, 'userId', a.user_id, 'assignedBy', a.assigned_by, 'assignedAt', a.assigned_at) order by a.assigned_at) from task_assignees a where a.task_id = t.id), '[]'::json) as assignees,
    coalesce((select json_agg(json_build_object('id', c.id, 'taskId', c.task_id, 'text', c.text, 'completed', c.done, 'order', c.position) order by c.position, c.id) from checklist_items c where c.task_id = t.id), '[]'::json) as checklists,
    coalesce((select json_agg(json_build_object('taskId', tl.task_id, 'labelId', l.id, 'label', json_build_object('id', l.id, 'projectId', l.project_id, 'name', l.name, 'color', l.color, 'createdAt', l.created_at)) order by l.name) from task_labels tl join labels l on l.id = tl.label_id where tl.task_id = t.id), '[]'::json) as labels,
    coalesce((select json_agg(json_build_object('id', c.id, 'taskId', c.task_id, 'authorId', c.author_id, 'body', c.body, 'createdAt', c.created_at, 'editedAt', c.edited_at) order by c.created_at) from task_comments c where c.task_id = t.id), '[]'::json) as comments,
    coalesce((select json_agg(json_build_object('id', a.id, 'taskId', a.task_id, 'filename', a.filename, 'mimeType', a.mime_type, 'size', a.size_bytes, 'uploadedBy', a.uploaded_by, 'createdAt', a.created_at) order by a.created_at) from task_attachments a where a.task_id = t.id), '[]'::json) as attachments,
    coalesce((select json_agg(json_build_object('documentId', td.document_id)) from task_documents td where td.task_id = t.id), '[]'::json) as documents,
    coalesce((select json_agg(json_build_object('id', l.id, 'taskId', l.task_id, 'url', coalesce(l.url, ''), 'title', l.title, 'addedBy', l.created_by, 'createdAt', l.created_at) order by l.created_at) from task_links l where l.task_id = t.id and l.kind = 'url'), '[]'::json) as links,
    '[]'::json as subtasks
    from tasks t";

pub async fn task_view(db: &PgPool, id: Uuid) -> ApiResult<TaskView> {
    Ok(sqlx::query_as(&format!("{TASK_SELECT} where t.id = $1"))
        .bind(id)
        .fetch_one(db)
        .await?)
}

pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Apunta un hecho en el historial. Alimenta la actividad, el burndown y la velocidad.
pub async fn log_event(db: &PgPool, task: &TaskView, kind: &str, actor: Option<Uuid>, data: Value) {
    let res = sqlx::query(
        "insert into task_events (task_id, project_id, board_id, sprint_id, kind, actor_id, data) values ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(task.id)
    .bind(task.project_id)
    .bind(task.board_id)
    .bind(task.sprint_id)
    .bind(kind)
    .bind(actor)
    .bind(data)
    .execute(db)
    .await;
    if let Err(e) = res {
        tracing::warn!("could not log task event: {e}");
    }
}

pub async fn emit_task(
    state: &AppState,
    project_id: Uuid,
    board_id: Uuid,
    task_id: Uuid,
    kind: &str,
) {
    state.events.emit(
        kind,
        json!({ "projectId": project_id, "boardId": board_id, "taskId": task_id }),
        access::project_audience(&state.db, project_id).await,
    );
}

pub async fn validate_assignees(state: &AppState, project_id: Uuid, ids: &[Uuid]) -> ApiResult<()> {
    if ids.len() > 20 {
        return Err(ApiError::validation("At most 20 assignees"));
    }
    let audience = access::project_audience(&state.db, project_id).await;
    if ids.iter().any(|id| !audience.contains(id)) {
        return Err(ApiError::validation(
            "Every assignee must be able to see the project",
        ));
    }
    Ok(())
}

pub async fn validate_labels(db: &PgPool, project_id: Uuid, ids: &[Uuid]) -> ApiResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let (n,): (i64,) =
        sqlx::query_as("select count(*) from labels where project_id = $1 and id = any($2)")
            .bind(project_id)
            .bind(ids)
            .fetch_one(db)
            .await?;
    if n as usize != ids.iter().collect::<std::collections::HashSet<_>>().len() {
        return Err(ApiError::validation(
            "Some label does not exist or belongs to another project",
        ));
    }
    Ok(())
}

fn check_title(title: &str) -> ApiResult<String> {
    let t = title.trim();
    if t.is_empty() || t.chars().count() > 255 {
        return Err(ApiError::validation("Title must be 1-255 characters"));
    }
    Ok(t.to_string())
}

/// Acepta `HIGH` y `high`: la pantalla habla en mayúsculas y el MCP en minúsculas.
fn check_priority(p: &str) -> ApiResult<()> {
    if matches!(p, "low" | "medium" | "high" | "urgent") {
        Ok(())
    } else {
        Err(ApiError::validation(
            "Priority must be low, medium, high or urgent",
        ))
    }
}

// --- Listado y detalle ----------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    /// `active`, `backlog` o el id de un sprint (forma corta del MCP).
    sprint: Option<String>,
    sprint_id: Option<Uuid>,
    /// Solo las que no están en ningún sprint.
    backlog: Option<bool>,
    /// Lo terminado en sprints ya cerrados.
    closed: Option<bool>,
    limit: Option<i64>,
    page: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let mut sprint_id = q.sprint_id;
    let mut backlog_only = q.backlog.unwrap_or(false);
    match q.sprint.as_deref() {
        None | Some("") => {}
        Some("backlog") => backlog_only = true,
        Some("active") => {
            let active: Option<(Uuid,)> =
                sqlx::query_as("select id from sprints where board_id = $1 and status = 'active'")
                    .bind(board_id)
                    .fetch_optional(&state.db)
                    .await?;
            match active {
                Some((id,)) => sprint_id = Some(id),
                // Sin sprint activo, «el sprint de ahora» está vacío: no se devuelve todo el tablero.
                None => return Ok(Json(json!({ "items": [], "total": 0 }))),
            }
        }
        Some(other) => {
            sprint_id = Some(
                other
                    .parse()
                    .map_err(|_| ApiError::validation("Invalid sprint"))?,
            )
        }
    }
    let closed = q.closed.unwrap_or(false);
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    let offset = (q.page.unwrap_or(1).max(1) - 1) * limit;
    let filter = "t.board_id = $1 and ($2::uuid is null or t.sprint_id = $2) and (not $3 or t.sprint_id is null)
         and (not $4 or (t.completed_at is not null and exists (select 1 from sprints s where s.id = t.sprint_id and s.status = 'completed')))";
    let rows: Vec<TaskView> = sqlx::query_as(&format!(
        "{TASK_SELECT} where {filter} order by t.position, t.created_at limit $5 offset $6"
    ))
    .bind(board_id)
    .bind(sprint_id)
    .bind(backlog_only)
    .bind(closed)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let (total,): (i64,) = sqlx::query_as(&format!("select count(*) from tasks t where {filter}"))
        .bind(board_id)
        .bind(sprint_id)
        .bind(backlog_only)
        .bind(closed)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(json!({ "items": rows, "total": total })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct ChecklistItem {
    id: Uuid,
    text: String,
    done: bool,
    position: f64,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct LinkView {
    id: Uuid,
    kind: String,
    url: Option<String>,
    title: Option<String>,
    target_task: Option<Uuid>,
    target_title: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct AttachmentView {
    id: Uuid,
    filename: String,
    mime_type: String,
    size_bytes: i32,
    uploaded_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct LinkedDoc {
    id: Uuid,
    title: String,
}

async fn detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_task(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let task = task_view(&state.db, id).await?;
    let checklist: Vec<ChecklistItem> = sqlx::query_as("select id, text, done, position from checklist_items where task_id = $1 order by position, id")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    let links: Vec<LinkView> = sqlx::query_as(
        "select l.id, l.kind, l.url, l.title, l.target_task, t.title as target_title
         from task_links l left join tasks t on t.id = l.target_task where l.task_id = $1 order by l.created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let attachments: Vec<AttachmentView> = sqlx::query_as(
        "select id, filename, mime_type, size_bytes, uploaded_by, created_at from task_attachments where task_id = $1 order by created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let documents: Vec<LinkedDoc> = sqlx::query_as(
        "select d.id, d.title from task_documents td join documents d on d.id = td.document_id where td.task_id = $1 order by d.title",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        json!({ "task": task, "checklist": checklist, "links": links, "attachments": attachments, "documents": documents }),
    ))
}

// --- Alta -----------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateTask {
    column_id: Option<Uuid>,
    title: String,
    description: Option<String>,
    priority: Option<String>,
    due_date: Option<DateTime<Utc>>,
    #[serde(alias = "estimatePoints")]
    estimate: Option<i32>,
    assignee_ids: Option<Vec<Uuid>>,
    label_ids: Option<Vec<Uuid>>,
    sprint_id: Option<Uuid>,
    /// Crear explícitamente en el backlog de un tablero Scrum.
    backlog: Option<bool>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
    Json(b): Json<CreateTask>,
) -> ApiResult<Json<TaskView>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let title = check_title(&b.title)?;
    let priority = b
        .priority
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_else(|| "medium".into());
    check_priority(&priority)?;
    if b.estimate.is_some_and(|e| e < 0) {
        return Err(ApiError::validation("Estimate cannot be negative"));
    }
    let assignees = b.assignee_ids.clone().unwrap_or_default();
    validate_assignees(&state, project_id, &assignees).await?;
    let labels = b.label_ids.clone().unwrap_or_default();
    validate_labels(&state.db, project_id, &labels).await?;

    let col: Option<(Uuid, bool)> = match b.column_id {
        Some(cid) => {
            sqlx::query_as("select id, is_done from board_columns where id = $1 and board_id = $2")
                .bind(cid)
                .bind(board_id)
                .fetch_optional(&state.db)
                .await?
        }
        None => sqlx::query_as(
            "select id, is_done from board_columns where board_id = $1 order by position limit 1",
        )
        .bind(board_id)
        .fetch_optional(&state.db)
        .await?,
    };
    let (column_id, is_done) =
        col.ok_or_else(|| ApiError::validation("The column does not belong to this board"))?;

    let (scrum,): (bool,) = sqlx::query_as("select scrum_enabled from boards where id = $1")
        .bind(board_id)
        .fetch_one(&state.db)
        .await?;
    let sprint_id = if !scrum {
        None
    } else if b.backlog == Some(true) {
        None
    } else if let Some(s) = b.sprint_id {
        let ok: Option<(i32,)> = sqlx::query_as(
            "select 1 from sprints where id = $1 and board_id = $2 and status <> 'completed'",
        )
        .bind(s)
        .bind(board_id)
        .fetch_optional(&state.db)
        .await?;
        ok.ok_or_else(|| ApiError::validation("The sprint is not open on this board"))?;
        Some(s)
    } else {
        // Crear en el Kanban ata la tarea al sprint activo; sin sprint activo cae en el backlog.
        sqlx::query_as::<_, (Uuid,)>(
            "select id from sprints where board_id = $1 and status = 'active'",
        )
        .bind(board_id)
        .fetch_optional(&state.db)
        .await?
        .map(|r| r.0)
    };

    let mut tx = state.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into tasks (project_id, board_id, column_id, sprint_id, title, description, priority, due_date, estimate, reporter_id, completed_at, position)
         values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10, case when $11 then now() end,
                 coalesce((select max(position) from tasks where column_id = $3), 0) + 1024)
         returning id",
    )
    .bind(project_id)
    .bind(board_id)
    .bind(column_id)
    .bind(sprint_id)
    .bind(title)
    .bind(b.description.unwrap_or_default())
    .bind(priority)
    .bind(b.due_date)
    .bind(b.estimate)
    .bind(user.id)
    .bind(is_done)
    .fetch_one(&mut *tx)
    .await?;
    for a in &assignees {
        sqlx::query("insert into task_assignees (task_id, user_id, assigned_by) values ($1,$2,$3) on conflict do nothing").bind(id).bind(a).bind(user.id).execute(&mut *tx).await?;
    }
    for l in &labels {
        sqlx::query(
            "insert into task_labels (task_id, label_id) values ($1,$2) on conflict do nothing",
        )
        .bind(id)
        .bind(l)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let task = task_view(&state.db, id).await?;
    log_event(&state.db, &task, "created", Some(user.id), json!({ "points": task.estimate, "sprintId": task.sprint_id, "done": task.completed_at.is_some() })).await;
    for a in assignees.iter().filter(|a| **a != user.id) {
        notify(&state, *a, "task.assigned", json!({ "taskId": id, "projectId": project_id, "title": task.title, "actorId": user.id })).await;
    }
    emit_task(&state, project_id, board_id, id, "task.created").await;
    Ok(Json(task))
}

// --- Edición --------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateTask {
    title: Option<String>,
    description: Option<String>,
    priority: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    due_date: Option<Option<DateTime<Utc>>>,
    #[serde(default, deserialize_with = "double_option")]
    #[serde(alias = "estimatePoints")]
    estimate: Option<Option<i32>>,
    assignee_ids: Option<Vec<Uuid>>,
    label_ids: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "double_option")]
    sprint_id: Option<Option<Uuid>>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateTask>,
) -> ApiResult<Json<TaskView>> {
    let project_id = access::project_of_task(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let before = task_view(&state.db, id).await?;
    let title = b.title.as_deref().map(check_title).transpose()?;
    let priority_lc = b.priority.as_deref().map(str::to_lowercase);
    if let Some(p) = &priority_lc {
        check_priority(p)?;
    }
    if let Some(Some(e)) = b.estimate {
        if e < 0 {
            return Err(ApiError::validation("Estimate cannot be negative"));
        }
    }
    if let Some(ids) = &b.assignee_ids {
        validate_assignees(&state, project_id, ids).await?;
    }
    if let Some(ids) = &b.label_ids {
        validate_labels(&state.db, project_id, ids).await?;
    }
    if let Some(Some(s)) = b.sprint_id {
        let ok: Option<(i32,)> = sqlx::query_as(
            "select 1 from sprints where id = $1 and board_id = $2 and status <> 'completed'",
        )
        .bind(s)
        .bind(before.board_id)
        .fetch_optional(&state.db)
        .await?;
        ok.ok_or_else(|| ApiError::validation("The sprint is not open on this board"))?;
    }

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "update tasks set title = coalesce($2, title), description = coalesce($3, description), priority = coalesce($4, priority),
            due_date = case when $5 then $6 else due_date end,
            estimate = case when $7 then $8 else estimate end,
            sprint_id = case when $9 then $10 else sprint_id end,
            updated_at = now()
         where id = $1",
    )
    .bind(id)
    .bind(title)
    .bind(b.description)
    .bind(priority_lc.as_deref())
    .bind(b.due_date.is_some())
    .bind(b.due_date.flatten())
    .bind(b.estimate.is_some())
    .bind(b.estimate.flatten())
    .bind(b.sprint_id.is_some())
    .bind(b.sprint_id.flatten())
    .execute(&mut *tx)
    .await?;
    let mut newly_assigned: Vec<Uuid> = vec![];
    if let Some(ids) = &b.assignee_ids {
        sqlx::query("delete from task_assignees where task_id = $1 and not (user_id = any($2))")
            .bind(id)
            .bind(ids)
            .execute(&mut *tx)
            .await?;
        for a in ids {
            let r = sqlx::query("insert into task_assignees (task_id, user_id, assigned_by) values ($1,$2,$3) on conflict do nothing").bind(id).bind(a).bind(user.id).execute(&mut *tx).await?;
            if r.rows_affected() > 0 {
                newly_assigned.push(*a);
            }
        }
    }
    if let Some(ids) = &b.label_ids {
        sqlx::query("delete from task_labels where task_id = $1 and not (label_id = any($2))")
            .bind(id)
            .bind(ids)
            .execute(&mut *tx)
            .await?;
        for l in ids {
            sqlx::query(
                "insert into task_labels (task_id, label_id) values ($1,$2) on conflict do nothing",
            )
            .bind(id)
            .bind(l)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;

    let after = task_view(&state.db, id).await?;
    if after.priority != before.priority {
        log_event(
            &state.db,
            &after,
            "priority_changed",
            Some(user.id),
            json!({ "from": before.priority, "to": after.priority }),
        )
        .await;
    }
    if after.estimate != before.estimate {
        log_event(
            &state.db,
            &after,
            "estimate_changed",
            Some(user.id),
            json!({ "from": before.estimate, "to": after.estimate }),
        )
        .await;
    }
    if after.sprint_id != before.sprint_id {
        // El burndown necesita saber con cuántos puntos entró o salió una tarea del sprint.
        log_event(&state.db, &after, "sprint_changed", Some(user.id), json!({ "from": before.sprint_id, "to": after.sprint_id, "points": after.estimate, "done": after.completed_at.is_some() })).await;
    }
    if !newly_assigned.is_empty() {
        log_event(
            &state.db,
            &after,
            "assigned",
            Some(user.id),
            json!({ "userIds": newly_assigned }),
        )
        .await;
    }
    for a in newly_assigned.iter().filter(|a| **a != user.id) {
        notify(&state, *a, "task.assigned", json!({ "taskId": id, "projectId": project_id, "title": after.title, "actorId": user.id })).await;
    }
    emit_task(&state, project_id, after.board_id, id, "task.updated").await;
    Ok(Json(after))
}

// --- Movimiento -----------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MoveTask {
    column_id: Uuid,
    /// La tarea delante de la que se coloca. Sin valor: al final de la columna.
    before_task_id: Option<Uuid>,
    /// Posición explícita, ya calculada por el cliente (punto medio entre vecinas). Gana a `beforeTaskId`.
    order: Option<f64>,
}

/// Tras muchas inserciones en el mismo hueco, las posiciones se renumeran.
async fn renumber(db: &PgPool, column_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "update tasks t set position = r.n * 1024.0 from
         (select id, row_number() over (order by position, created_at) as n from tasks where column_id = $1) r
         where t.id = r.id",
    )
    .bind(column_id)
    .execute(db)
    .await?;
    Ok(())
}

async fn move_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<MoveTask>,
) -> ApiResult<Json<TaskView>> {
    let project_id = access::project_of_task(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let before = task_view(&state.db, id).await?;
    let target: Option<(bool, String)> =
        sqlx::query_as("select is_done, name from board_columns where id = $1 and board_id = $2")
            .bind(b.column_id)
            .bind(before.board_id)
            .fetch_optional(&state.db)
            .await?;
    let (target_done, _target_name) =
        target.ok_or_else(|| ApiError::validation("The column does not belong to this board"))?;

    let position = loop {
        if let Some(explicit) = b.order {
            break explicit;
        }
        let pos = match b.before_task_id {
            Some(before_id) => {
                let anchor: Option<(f64,)> = sqlx::query_as(
                    "select position from tasks where id = $1 and column_id = $2 and id <> $3",
                )
                .bind(before_id)
                .bind(b.column_id)
                .bind(id)
                .fetch_optional(&state.db)
                .await?;
                let (anchor,) = anchor.ok_or_else(|| {
                    ApiError::validation("beforeTaskId is not in the target column")
                })?;
                let prev: (Option<f64>,) = sqlx::query_as("select max(position) from tasks where column_id = $1 and position < $2 and id <> $3")
                    .bind(b.column_id)
                    .bind(anchor)
                    .bind(id)
                    .fetch_one(&state.db)
                    .await?;
                match prev.0 {
                    Some(p) if (anchor - p) < 1e-6 => {
                        renumber(&state.db, b.column_id).await?;
                        continue;
                    }
                    Some(p) => (p + anchor) / 2.0,
                    None => anchor - 1024.0,
                }
            }
            None => {
                let max: (Option<f64>,) = sqlx::query_as(
                    "select max(position) from tasks where column_id = $1 and id <> $2",
                )
                .bind(b.column_id)
                .bind(id)
                .fetch_one(&state.db)
                .await?;
                max.0.unwrap_or(0.0) + 1024.0
            }
        };
        break pos;
    };

    let was_done = before.completed_at.is_some();
    sqlx::query(
        "update tasks set column_id = $2, position = $3, updated_at = now(),
            completed_at = case when $4 then coalesce(completed_at, now()) else null end
         where id = $1",
    )
    .bind(id)
    .bind(b.column_id)
    .bind(position)
    .bind(target_done)
    .execute(&state.db)
    .await?;
    let after = task_view(&state.db, id).await?;
    if before.column_id != b.column_id {
        log_event(
            &state.db,
            &after,
            "moved",
            Some(user.id),
            json!({ "from": before.column_id, "to": b.column_id }),
        )
        .await;
        if target_done && !was_done {
            log_event(
                &state.db,
                &after,
                "completed",
                Some(user.id),
                json!({ "points": after.estimate }),
            )
            .await;
        } else if !target_done && was_done {
            log_event(
                &state.db,
                &after,
                "reopened",
                Some(user.id),
                json!({ "points": after.estimate }),
            )
            .await;
        }
    }
    emit_task(&state, project_id, after.board_id, id, "task.updated").await;
    Ok(Json(after))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_task(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let task = task_view(&state.db, id).await?;
    log_event(
        &state.db,
        &task,
        "deleted",
        Some(user.id),
        json!({ "points": task.estimate, "wasDone": task.completed_at.is_some() }),
    )
    .await;
    sqlx::query("delete from tasks where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    emit_task(&state, project_id, task.board_id, id, "task.deleted").await;
    Ok(Json(json!({ "ok": true })))
}

async fn events(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_task(&state.db, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    #[derive(Serialize, sqlx::FromRow)]
    #[serde(rename_all = "camelCase")]
    struct Ev {
        id: Uuid,
        kind: String,
        actor_id: Option<Uuid>,
        data: Value,
        occurred_at: DateTime<Utc>,
    }
    let rows: Vec<Ev> = sqlx::query_as("select id, kind, actor_id, data, occurred_at from task_events where task_id = $1 order by occurred_at desc limit 100")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(json!({ "items": rows })))
}

// --- Mis tareas -----------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MineQuery {
    organization_id: Option<Uuid>,
    include_done: Option<bool>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct MyTask {
    id: Uuid,
    title: String,
    priority: String,
    due_date: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    project_id: Uuid,
    project_name: String,
    project_slug: String,
    organization_id: Uuid,
    board_id: Uuid,
    column_name: String,
}

async fn mine(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<MineQuery>,
) -> ApiResult<Json<Value>> {
    let rows: Vec<MyTask> = sqlx::query_as(
        "select t.id, t.title, t.priority, t.due_date, t.completed_at, t.project_id, p.name as project_name, p.slug as project_slug,
                p.organization_id, t.board_id, c.name as column_name
         from task_assignees a
         join tasks t on t.id = a.task_id
         join projects p on p.id = t.project_id and not p.archived
         join board_columns c on c.id = t.column_id
         join organization_members sm on sm.organization_id = p.organization_id and sm.user_id = $1
         where a.user_id = $1 and ($2::uuid is null or p.organization_id = $2) and ($3 or not c.is_done)
           and ($4::uuid is null or p.organization_id = $4)
         order by t.due_date nulls last, t.updated_at desc limit 300",
    )
    .bind(user.id)
    .bind(q.organization_id)
    .bind(q.include_done.unwrap_or(false))
    .bind(user.scope_organization)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "items": rows })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/boards/{board_id}/tasks", get(list).post(create))
        .route("/tasks/{id}", get(detail).patch(update).delete(remove))
        .route("/tasks/{id}/move", post(move_task))
        .route("/tasks/{id}/events", get(events))
        .route("/me/tasks", get(mine))
}
