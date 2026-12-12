//! Scrum como capa sobre el Kanban: sprints, backlog (= tareas sin sprint), burndown y velocidad.
//!
//! Reglas heredadas del diseño anterior:
//! - A lo sumo un sprint activo por tablero (lo impone un índice único parcial).
//! - Cerrar un sprint con trabajo sin terminar **siempre pregunta**: nunca mueve nada en silencio.
//! - El límite WIP de las columnas es blando: avisa, no bloquea.

use std::collections::HashMap;

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    modules::boards::notify_board,
    state::AppState,
};

/// Una fecha de sprint viaja como instante a mediodía UTC: la web la lee con `new Date()` y a esa hora cae en el
/// mismo día en cualquier zona horaria (a medianoche UTC, en América saldría el día anterior).
fn noon<S: serde::Serializer>(d: &Option<NaiveDate>, s: S) -> Result<S::Ok, S::Error> {
    match d {
        Some(d) => s.serialize_str(&format!("{}T12:00:00.000Z", d.format("%Y-%m-%d"))),
        None => s.serialize_none(),
    }
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct SprintView {
    id: Uuid,
    board_id: Uuid,
    name: String,
    goal: Option<String>,
    status: String,
    #[serde(serialize_with = "noon")]
    start_date: Option<NaiveDate>,
    #[serde(serialize_with = "noon")]
    end_date: Option<NaiveDate>,
    started_at: Option<DateTime<Utc>>,
    closed_at: Option<DateTime<Utc>>,
    close_summary: Option<Value>,
    created_at: DateTime<Utc>,
    task_count: i64,
    points: i64,
    done_points: i64,
}

const SPRINT_SELECT: &str = "select s.id, s.board_id, s.name, s.goal, case s.status when 'completed' then 'CLOSED' else upper(s.status) end as status, s.start_date, s.end_date, s.started_at, s.closed_at,
    s.close_summary, s.created_at,
    (select count(*) from tasks t where t.sprint_id = s.id) as task_count,
    (select coalesce(sum(t.estimate), 0) from tasks t where t.sprint_id = s.id) as points,
    (select coalesce(sum(t.estimate), 0) from tasks t where t.sprint_id = s.id and t.completed_at is not null) as done_points
    from sprints s";

async fn sprint_context(state: &AppState, id: Uuid) -> ApiResult<(Uuid, Uuid, String)> {
    let r: Option<(Uuid, Uuid, String)> = sqlx::query_as("select s.board_id, b.project_id, s.status from sprints s join boards b on b.id = s.board_id where s.id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    r.ok_or_else(ApiError::not_found)
}

async fn one(state: &AppState, id: Uuid) -> ApiResult<SprintView> {
    Ok(sqlx::query_as(&format!("{SPRINT_SELECT} where s.id = $1"))
        .bind(id)
        .fetch_one(&state.db)
        .await?)
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
) -> ApiResult<Json<Vec<SprintView>>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let rows = sqlx::query_as(&format!(
        "{SPRINT_SELECT} where s.board_id = $1 order by case s.status when 'active' then 0 when 'planned' then 1 else 2 end, s.created_at desc"
    ))
    .bind(board_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewSprint {
    name: String,
    goal: Option<String>,
}

fn sprint_name(n: &str) -> ApiResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(ApiError::validation("Name must be 1-60 characters"));
    }
    Ok(n.to_string())
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
    Json(b): Json<NewSprint>,
) -> ApiResult<Json<SprintView>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    let (scrum,): (bool,) = sqlx::query_as("select scrum_enabled from boards where id = $1")
        .bind(board_id)
        .fetch_one(&state.db)
        .await?;
    if !scrum {
        return Err(ApiError::conflict(
            "SCRUM_DISABLED",
            "Turn Scrum on for this board first",
        ));
    }
    let (id,): (Uuid,) =
        sqlx::query_as("insert into sprints (board_id, name, goal) values ($1,$2,$3) returning id")
            .bind(board_id)
            .bind(sprint_name(&b.name)?)
            .bind(b.goal.filter(|g| !g.trim().is_empty()))
            .fetch_one(&state.db)
            .await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(one(&state, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditSprint {
    name: Option<String>,
    goal: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<EditSprint>,
) -> ApiResult<Json<SprintView>> {
    let (board_id, project_id, status) = sprint_context(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if status == "completed" {
        return Err(ApiError::conflict(
            "SPRINT_CLOSED",
            "A closed sprint cannot be edited",
        ));
    }
    let name = b.name.as_deref().map(sprint_name).transpose()?;
    sqlx::query("update sprints set name = coalesce($2, name), goal = coalesce($3, goal), start_date = coalesce($4, start_date), end_date = coalesce($5, end_date) where id = $1")
        .bind(id)
        .bind(name)
        .bind(b.goal)
        .bind(b.start_date)
        .bind(b.end_date)
        .execute(&state.db)
        .await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(one(&state, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StartSprint {
    start_date: Option<NaiveDate>,
    end_date: NaiveDate,
}

async fn start(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<StartSprint>,
) -> ApiResult<Json<SprintView>> {
    let (board_id, project_id, status) = sprint_context(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if status != "planned" {
        return Err(ApiError::conflict(
            "SPRINT_NOT_PLANNED",
            "Only a planned sprint can start",
        ));
    }
    let start_date = b.start_date.unwrap_or_else(|| Utc::now().date_naive());
    if b.end_date < start_date {
        return Err(ApiError::validation(
            "The end date cannot be before the start date",
        ));
    }
    sqlx::query("update sprints set status = 'active', start_date = $2, end_date = $3, started_at = now() where id = $1")
        .bind(id)
        .bind(start_date)
        .bind(b.end_date)
        .execute(&state.db)
        .await
        .map_err(|e| match e {
            // El índice único parcial impide dos activos a la vez.
            sqlx::Error::Database(ref d) if d.is_unique_violation() => ApiError::conflict("SPRINT_ACTIVE", "This board already has an active sprint"),
            other => other.into(),
        })?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(one(&state, id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CloseSprint {
    /// Qué se hace con cada tarea sin terminar. Cerrar con alguna sin resolver devuelve 409 con la lista.
    #[serde(default)]
    resolutions: Vec<Resolution>,
    /// Nombre del sprint planeado que se crea si hay tareas que pasan al siguiente y no existe ninguno.
    next_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Resolution {
    task_id: Uuid,
    /// `backlog` o `nextSprint`.
    action: String,
}

async fn close(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<CloseSprint>,
) -> ApiResult<Json<SprintView>> {
    let (board_id, project_id, status) = sprint_context(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if status != "active" {
        return Err(ApiError::conflict(
            "SPRINT_NOT_ACTIVE",
            "Only an active sprint can be closed",
        ));
    }
    let unfinished: Vec<(Uuid, String, Uuid, String, String, Option<i32>)> = sqlx::query_as(
        "select t.id, t.title, t.column_id, c.name, upper(t.priority), t.estimate from tasks t join board_columns c on c.id = t.column_id
         where t.sprint_id = $1 and t.completed_at is null order by t.position",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let (finished, finished_points): (i64, i64) = sqlx::query_as("select count(*), coalesce(sum(estimate), 0)::bigint from tasks where sprint_id = $1 and completed_at is not null")
        .bind(id)
        .fetch_one(&state.db)
        .await?;

    // Cada tarea sin terminar necesita destino: si falta alguna, se pregunta (con la lista de las que faltan).
    let action_of = |task: Uuid| {
        b.resolutions
            .iter()
            .find(|r| r.task_id == task)
            .map(|r| r.action.as_str())
    };
    if b.resolutions
        .iter()
        .any(|r| r.action != "backlog" && r.action != "nextSprint")
    {
        return Err(ApiError::validation("action must be backlog or nextSprint"));
    }
    let pending: Vec<Value> = unfinished
        .iter()
        .filter(|t| action_of(t.0).is_none())
        .map(
            |t| json!({ "id": t.0, "title": t.1, "columnId": t.2, "status": t.3, "priority": t.4 }),
        )
        .collect();
    if !pending.is_empty() {
        return Err(ApiError::conflict(
            "SPRINT_HAS_PENDING_TASKS",
            format!("{} unfinished tasks: choose where they go", pending.len()),
        )
        .with_details(json!({ "pending": pending })));
    }

    let mut tx = state.db.begin().await?;
    let mut next: Option<Uuid> = None;
    if unfinished
        .iter()
        .any(|t| action_of(t.0) == Some("nextSprint"))
    {
        let existing: Option<(Uuid,)> = sqlx::query_as("select id from sprints where board_id = $1 and status = 'planned' order by created_at limit 1").bind(board_id).fetch_optional(&mut *tx).await?;
        next = Some(match existing {
            Some((sid,)) => sid,
            None => {
                let (n,): (i64,) =
                    sqlx::query_as("select count(*) + 1 from sprints where board_id = $1")
                        .bind(board_id)
                        .fetch_one(&mut *tx)
                        .await?;
                let name = b
                    .next_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| n.chars().count() >= 2)
                    .map(|n| n.chars().take(100).collect::<String>())
                    .unwrap_or_else(|| format!("Sprint {n}"));
                let (sid,): (Uuid,) = sqlx::query_as("insert into sprints (board_id, name, status) values ($1,$2,'planned') returning id").bind(board_id).bind(name).fetch_one(&mut *tx).await?;
                sid
            }
        });
    }
    let (mut carried, mut returned) = (0i64, 0i64);
    for (task_id, _, _, _, _, points) in &unfinished {
        let to_next = action_of(*task_id) == Some("nextSprint");
        let target = if to_next { next } else { None };
        if to_next {
            carried += 1
        } else {
            returned += 1
        }
        sqlx::query("update tasks set sprint_id = $2, updated_at = now() where id = $1")
            .bind(task_id)
            .bind(target)
            .execute(&mut *tx)
            .await?;
        sqlx::query("insert into task_events (task_id, project_id, board_id, sprint_id, kind, actor_id, data) values ($1,$2,$3,$4,'sprint_changed',$5,$6)")
            .bind(task_id)
            .bind(project_id)
            .bind(board_id)
            .bind(target)
            .bind(user.id)
            .bind(json!({ "from": id, "to": target, "points": points, "done": false }))
            .execute(&mut *tx)
            .await?;
    }
    let summary = json!({ "hechas": finished, "puntosHechos": finished_points, "alSiguiente": carried, "alBacklog": returned });
    sqlx::query("update sprints set status = 'completed', closed_at = now(), close_summary = $2 where id = $1").bind(id).bind(summary).execute(&mut *tx).await?;
    tx.commit().await?;
    notify_board(&state, project_id, board_id).await;
    Ok(Json(one(&state, id).await?))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (board_id, project_id, status) = sqlx::query_as::<_, (Uuid, Uuid, String)>("select s.board_id, b.project_id, s.status from sprints s join boards b on b.id = s.board_id where s.id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(ApiError::not_found)?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if status != "planned" {
        return Err(ApiError::conflict(
            "SPRINT_NOT_PLANNED",
            "Only a planned sprint can be deleted",
        ));
    }
    sqlx::query("delete from sprints where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?; // sus tareas vuelven al backlog (on delete set null)
    notify_board(&state, project_id, board_id).await;
    Ok(Json(json!({ "ok": true })))
}

// --- Burndown y velocidad -------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct EventRow {
    task_id: Uuid,
    kind: String,
    data: Value,
    occurred_at: DateTime<Utc>,
    sprint_id: Option<Uuid>,
}

#[derive(Default, Clone, Copy)]
struct TaskState {
    in_sprint: bool,
    points: i64,
    done: bool,
    /// Entró después de empezar el sprint: es alcance añadido.
    added: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BurnPoint {
    date: NaiveDate,
    scope: i64,
    remaining: i64,
    added: i64,
    ideal: f64,
}

async fn burndown(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let (_, project_id, _) = sprint_context(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let sprint = one(&state, id).await?;
    let (Some(started), Some(start), Some(end)) =
        (sprint.started_at, sprint.start_date, sprint.end_date)
    else {
        return Ok(Json(json!({ "points": [] })));
    };
    let events: Vec<EventRow> = sqlx::query_as(
        "select task_id, kind, data, occurred_at, sprint_id from task_events
         where sprint_id = $1 or data->>'from' = $2 or data->>'to' = $2 order by occurred_at, id",
    )
    .bind(id)
    .bind(id.to_string())
    .fetch_all(&state.db)
    .await?;

    let last_day = match sprint.closed_at {
        Some(c) => c.date_naive().min(end.max(start)),
        None => Utc::now().date_naive().min(end.max(start)),
    };
    let mut states: HashMap<Uuid, TaskState> = HashMap::new();
    let mut points = vec![];
    let mut idx = 0;
    let sid = id.to_string();
    let mut initial_scope: Option<i64> = None;
    let mut day = start;
    while day <= last_day {
        let day_end = (day + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc();
        while idx < events.len() && events[idx].occurred_at < day_end {
            let e = &events[idx];
            let st = states.entry(e.task_id).or_default();
            let pts = e.data.get("points").and_then(Value::as_i64).unwrap_or(0);
            match e.kind.as_str() {
                "created" if e.sprint_id == Some(id) => {
                    st.in_sprint = true;
                    st.points = pts;
                    st.done = e.data.get("done").and_then(Value::as_bool).unwrap_or(false);
                    st.added = e.occurred_at > started;
                }
                "sprint_changed" => {
                    if e.data.get("to").and_then(Value::as_str) == Some(sid.as_str()) {
                        st.in_sprint = true;
                        st.points = pts;
                        st.done = e.data.get("done").and_then(Value::as_bool).unwrap_or(false);
                        st.added = e.occurred_at > started;
                    } else if e.data.get("from").and_then(Value::as_str) == Some(sid.as_str()) {
                        st.in_sprint = false;
                    }
                }
                "estimate_changed" => {
                    st.points = e.data.get("to").and_then(Value::as_i64).unwrap_or(0)
                }
                "completed" => st.done = true,
                "reopened" => st.done = false,
                "deleted" => st.in_sprint = false,
                _ => {}
            }
            idx += 1;
        }
        let scope: i64 = states
            .values()
            .filter(|s| s.in_sprint)
            .map(|s| s.points)
            .sum();
        let done: i64 = states
            .values()
            .filter(|s| s.in_sprint && s.done)
            .map(|s| s.points)
            .sum();
        let added: i64 = states
            .values()
            .filter(|s| s.in_sprint && s.added)
            .map(|s| s.points)
            .sum();
        let base = *initial_scope.get_or_insert(scope - added);
        let total_days = (end - start).num_days().max(1) as f64;
        let elapsed = (day - start).num_days() as f64;
        points.push(BurnPoint {
            date: day,
            scope,
            remaining: scope - done,
            added,
            ideal: (base as f64 * (1.0 - elapsed / total_days)).max(0.0),
        });
        day += Duration::days(1);
    }
    Ok(Json(
        json!({ "points": points, "startDate": start, "endDate": end }),
    ))
}

async fn velocity(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let rows: Vec<(Uuid, String, Option<Value>, Option<DateTime<Utc>>)> =
        sqlx::query_as("select id, name, close_summary, closed_at from sprints where board_id = $1 and status = 'completed' order by closed_at desc limit 12")
            .bind(board_id)
            .fetch_all(&state.db)
            .await?;
    let items: Vec<Value> = rows
        .into_iter()
        .rev()
        .map(|(id, name, summary, closed)| {
            json!({ "sprintId": id, "name": name, "points": summary.as_ref().and_then(|s| s.get("puntosHechos")).cloned().unwrap_or(json!(0)), "closedAt": closed })
        })
        .collect();
    let avg = if items.is_empty() {
        0.0
    } else {
        items
            .iter()
            .map(|i| i["points"].as_f64().unwrap_or(0.0))
            .sum::<f64>()
            / items.len() as f64
    };
    Ok(Json(json!({ "items": items, "average": avg })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/boards/{board_id}/sprints", get(list).post(create))
        .route("/boards/{board_id}/velocity", get(velocity))
        .route("/boards/{board_id}/sprints/metrics", get(metrics))
        .route("/sprints/{id}/tasks", post(add_tasks))
        .route("/sprints/{id}", axum::routing::patch(update).delete(remove))
        .route("/sprints/{id}/start", post(start))
        .route("/sprints/{id}/close", post(close))
        .route("/sprints/{id}/burndown", get(burndown))
}

// --- Métricas para la pantalla y alta de tareas en un sprint ---------------------------------

/// Una fila por tarea del tablero con lo mínimo para dibujar burndown y velocidad en el cliente.
async fn metrics(
    State(state): State<AppState>,
    user: AuthUser,
    Path(board_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let project_id = access::project_of_board(&state.db, board_id).await?;
    access::require(&state.db, &user, project_id, Role::Viewer).await?;
    let rows: Vec<(Uuid, Option<Uuid>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<i32>)> = sqlx::query_as(
        "select t.id, t.sprint_id,
                (select max(e.occurred_at) from task_events e where e.task_id = t.id and e.kind in ('created', 'sprint_changed') and e.sprint_id is not distinct from t.sprint_id),
                t.completed_at, t.estimate
         from tasks t where t.board_id = $1 and t.sprint_id is not null",
    )
    .bind(board_id)
    .fetch_all(&state.db)
    .await?;
    let tasks: Vec<Value> = rows
        .into_iter()
        .map(|(id, sprint, assigned, done, points)| json!({ "id": id, "sprintId": sprint, "sprintAssignedAt": assigned, "completedAt": done, "estimatePoints": points }))
        .collect();
    let (ids,): (Value,) = sqlx::query_as("select coalesce(json_agg(id), '[]'::json)::jsonb from (select id from sprints where board_id = $1 and status = 'completed' order by closed_at desc limit 6) x")
        .bind(board_id)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(json!({ "velocitySprintIds": ids, "tasks": tasks })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddTasks {
    task_ids: Vec<Uuid>,
}

/// Mete tareas del backlog (o de otro sprint abierto) en este sprint.
async fn add_tasks(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<AddTasks>,
) -> ApiResult<Json<Value>> {
    let (board_id, project_id, status) = sprint_context(&state, id).await?;
    access::require(&state.db, &user, project_id, Role::Editor).await?;
    if status == "completed" {
        return Err(ApiError::conflict(
            "SPRINT_CLOSED",
            "A closed sprint cannot take tasks",
        ));
    }
    let rows: Vec<(Uuid, Option<Uuid>, Option<i32>, bool)> = sqlx::query_as("select id, sprint_id, estimate, completed_at is not null from tasks where id = any($1) and board_id = $2")
        .bind(&b.task_ids)
        .bind(board_id)
        .fetch_all(&state.db)
        .await?;
    if rows.len()
        != b.task_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
    {
        return Err(ApiError::validation(
            "Some task does not belong to this board",
        ));
    }
    for (task_id, from, points, done) in rows {
        sqlx::query("update tasks set sprint_id = $2, updated_at = now() where id = $1")
            .bind(task_id)
            .bind(id)
            .execute(&state.db)
            .await?;
        sqlx::query("insert into task_events (task_id, project_id, board_id, sprint_id, kind, actor_id, data) values ($1,$2,$3,$4,'sprint_changed',$5,$6)")
            .bind(task_id)
            .bind(project_id)
            .bind(board_id)
            .bind(id)
            .bind(user.id)
            .bind(json!({ "from": from, "to": id, "points": points, "done": done }))
            .execute(&state.db)
            .await?;
    }
    notify_board(&state, project_id, board_id).await;
    Ok(Json(json!({ "ok": true })))
}
