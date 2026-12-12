//! Servidor MCP (JSON-RPC sobre HTTP) en `POST /api/mcp`.
//!
//! No reimplementa nada: cada herramienta llama a **la propia API por dentro**, con el mismo
//! token de la petición. Así hereda permisos, validaciones y eventos en vivo, y no hay una segunda
//! lógica de negocio que mantener.

use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderMap, Method, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Map, Value};
use tower::ServiceExt;

use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

const PROTOCOL: &str = "2025-03-26";

struct Tool {
    name: &'static str,
    description: &'static str,
    /// Propiedades del esquema de entrada: `(nombre, tipo, descripción, ¿obligatoria?)`.
    params: &'static [(&'static str, &'static str, &'static str, bool)],
}

macro_rules! t {
    ($n:expr, $d:expr, [$($p:expr),*]) => { Tool { name: $n, description: $d, params: &[$($p),*] } };
}

const ID: &str = "string";

static TOOLS: &[Tool] = &[
    t!("list_organizations", "List the organizations you belong to.", []),
    t!("list_projects", "List the projects you can see in a organization.", [("organizationId", ID, "Organization id", true)]),
    t!("get_project", "Get one project, with your role in it.", [("projectId", ID, "Project id", true)]),
    t!("create_project", "Create a project in a organization.", [("organizationId", ID, "Organization id", true), ("name", "string", "Project name", true), ("description", "string", "Description", false)]),
    t!("list_project_members", "List a project's members and their roles.", [("projectId", ID, "Project id", true)]),
    t!("list_boards", "List a project's boards with their columns.", [("projectId", ID, "Project id", true)]),
    t!("create_board", "Create a board in a project.", [("projectId", ID, "Project id", true), ("name", "string", "Board name", true)]),
    t!("create_column", "Add a column to a board.", [("boardId", ID, "Board id", true), ("name", "string", "Column name", true), ("isDone", "boolean", "Marks where work ends", false)]),
    t!("list_tasks", "List a board's tasks. `sprint` can be 'active', 'backlog' or a sprint id.", [("boardId", ID, "Board id", true), ("sprint", "string", "active | backlog | sprint id", false)]),
    t!("get_task", "Get a task with its checklist, links, attachments and linked documents.", [("taskId", ID, "Task id", true)]),
    t!("create_task", "Create a task. Without columnId it goes to the first column.", [("boardId", ID, "Board id", true), ("title", "string", "Title", true), ("description", "string", "Description", false), ("columnId", ID, "Column id", false), ("priority", "string", "low | medium | high | urgent", false), ("dueDate", "string", "ISO 8601", false), ("estimate", "integer", "Story points", false), ("assigneeIds", "array", "User ids", false), ("labelIds", "array", "Label ids", false)]),
    t!("update_task", "Edit a task. Send only the fields to change; null clears dueDate/estimate/sprintId.", [("taskId", ID, "Task id", true), ("title", "string", "Title", false), ("description", "string", "Description", false), ("priority", "string", "low | medium | high | urgent", false), ("dueDate", "string", "ISO 8601 or null", false), ("estimate", "integer", "Points or null", false), ("assigneeIds", "array", "Full set of user ids", false), ("labelIds", "array", "Full set of label ids", false), ("sprintId", "string", "Sprint id or null for backlog", false)]),
    t!("move_task", "Move a task to a column (optionally before another task).", [("taskId", ID, "Task id", true), ("columnId", ID, "Target column", true), ("beforeTaskId", ID, "Place before this task", false)]),
    t!("delete_task", "Delete a task. Irreversible: confirm with your user first.", [("taskId", ID, "Task id", true)]),
    t!("list_comments", "List a task's comments.", [("taskId", ID, "Task id", true)]),
    t!("add_comment", "Comment on a task.", [("taskId", ID, "Task id", true), ("body", "string", "Comment text", true)]),
    t!("add_checklist_item", "Add an item to a task's checklist.", [("taskId", ID, "Task id", true), ("text", "string", "Item text", true)]),
    t!("set_checklist_item", "Edit or tick a checklist item.", [("itemId", ID, "Item id", true), ("text", "string", "New text", false), ("done", "boolean", "Done?", false)]),
    t!("list_labels", "List a project's labels.", [("projectId", ID, "Project id", true)]),
    t!("create_label", "Create a label. Color: primary, accent, info, warning, error or success.", [("projectId", ID, "Project id", true), ("name", "string", "Name", true), ("color", "string", "Color token", true)]),
    t!("list_sprints", "List a board's sprints with their progress.", [("boardId", ID, "Board id", true)]),
    t!("create_sprint", "Create a planned sprint (the board needs Scrum on).", [("boardId", ID, "Board id", true), ("name", "string", "Name", true), ("goal", "string", "Goal", false)]),
    t!("start_sprint", "Start a planned sprint.", [("sprintId", ID, "Sprint id", true), ("endDate", "string", "YYYY-MM-DD", true), ("startDate", "string", "YYYY-MM-DD, default today", false)]),
    t!("close_sprint", "Close the active sprint. Unfinished tasks all go to the backlog or to the next sprint (a new planned one is created when none exists).", [("sprintId", ID, "Sprint id", true), ("unfinished", "string", "backlog (default) | next", false), ("nextName", "string", "Name for the new next sprint", false)]),
    t!("list_documents", "List a project's documents (optionally search).", [("projectId", ID, "Project id", true), ("q", "string", "Search text", false)]),
    t!("get_document", "Read a document as markdown.", [("documentId", ID, "Document id", true)]),
    t!("create_document", "Create a document from markdown.", [("projectId", ID, "Project id", true), ("title", "string", "Title", true), ("markdown", "string", "Markdown body", false)]),
    t!("update_document", "Replace a document's content with markdown.", [("documentId", ID, "Document id", true), ("markdown", "string", "Markdown body", true), ("title", "string", "New title", false)]),
    t!("list_my_tasks", "Tasks assigned to you, nearest due date first.", [("includeDone", "boolean", "Include finished tasks", false)]),
    t!("list_notifications", "Your notification inbox.", []),
];

fn schema(t: &Tool) -> Value {
    let mut props = Map::new();
    let mut required = vec![];
    for (name, ty, desc, req) in t.params {
        let mut p = Map::new();
        p.insert("type".into(), json!(ty));
        p.insert("description".into(), json!(desc));
        if *ty == "array" {
            p.insert("items".into(), json!({ "type": "string" }));
        }
        props.insert((*name).into(), Value::Object(p));
        if *req {
            required.push(json!(name));
        }
    }
    json!({ "type": "object", "properties": props, "required": required })
}

/// Llama a la API por dentro con el token de la petición original.
/// Como `call`, pero devuelve también el estado y el cuerpo del error: hay herramientas que
/// necesitan leer `error.details` (p. ej. las tareas pendientes de un sprint).
async fn call_raw(
    state: &AppState,
    bearer: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Result<(axum::http::StatusCode, Value), String> {
    let router = state.router.get().ok_or("server not ready")?.clone();
    let mut req = Request::builder()
        .method(method)
        .uri(format!("/api{path}"))
        .header(header::AUTHORIZATION, bearer)
        .header(header::CONTENT_TYPE, "application/json");
    let payload = match body {
        Some(b) => Body::from(b.to_string()),
        None => Body::empty(),
    };
    req = req.header("x-forwarded-for", "mcp");
    let res = router
        .oneshot(req.body(payload).map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 8 * 1024 * 1024)
        .await
        .map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok((status, value))
}

async fn call(
    state: &AppState,
    bearer: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let (status, value) = call_raw(state, bearer, method, path, body).await?;
    if status.is_success() {
        Ok(value)
    } else {
        let msg = value
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("Request failed");
        let code = value
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("ERROR");
        Err(format!("{code}: {msg}"))
    }
}

/// Cierra un sprint. La API pide una decisión por cada tarea sin terminar; aquí el agente da una
/// sola (`backlog` o `next`) y se aplica a todas: primero se pregunta cuáles son, luego se cierra.
async fn close_sprint(state: &AppState, bearer: &str, a: &Value) -> Result<Value, String> {
    let path = format!("/sprints/{}/close", s(a, "sprintId")?);
    let action = match a.get("unfinished").and_then(Value::as_str) {
        Some("next") => "nextSprint",
        Some("backlog") | None => "backlog",
        Some(other) => {
            return Err(format!(
                "VALIDATION: unfinished must be backlog or next, got {other}"
            ))
        }
    };
    let mut body = json!({ "resolutions": [] });
    if let Some(name) = a.get("nextName") {
        body["nextName"] = name.clone();
    }
    let (status, value) = call_raw(state, bearer, Method::POST, &path, Some(body.clone())).await?;
    if status.is_success() {
        return Ok(value);
    }
    if value.pointer("/error/code").and_then(Value::as_str) != Some("SPRINT_HAS_PENDING_TASKS") {
        let msg = value
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("Request failed");
        let code = value
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("ERROR");
        return Err(format!("{code}: {msg}"));
    }
    let pending = value
        .pointer("/error/details/pending")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    body["resolutions"] = Value::Array(
        pending
            .iter()
            .map(|t| json!({ "taskId": t["id"], "action": action }))
            .collect(),
    );
    call(state, bearer, Method::POST, &path, Some(body)).await
}

fn s<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing argument: {key}"))
}

/// Copia solo las claves presentes, para no mandar campos que la API rechazaría.
fn pick(args: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    for k in keys {
        if let Some(v) = args.get(*k) {
            out.insert((*k).into(), v.clone());
        }
    }
    Value::Object(out)
}

async fn run_tool(state: &AppState, bearer: &str, name: &str, a: &Value) -> Result<Value, String> {
    use Method as M;
    match name {
        "list_organizations" => call(state, bearer, M::GET, "/organizations", None).await,
        "list_projects" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/organizations/{}/projects", s(a, "organizationId")?),
                None,
            )
            .await
        }
        "get_project" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/projects/{}", s(a, "projectId")?),
                None,
            )
            .await
        }
        "create_project" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/organizations/{}/projects", s(a, "organizationId")?),
                Some(pick(a, &["name", "description"])),
            )
            .await
        }
        "list_project_members" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/projects/{}/members", s(a, "projectId")?),
                None,
            )
            .await
        }
        "list_boards" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/projects/{}/boards", s(a, "projectId")?),
                None,
            )
            .await
        }
        "create_board" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/projects/{}/boards", s(a, "projectId")?),
                Some(pick(a, &["name"])),
            )
            .await
        }
        "create_column" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/boards/{}/columns", s(a, "boardId")?),
                Some(pick(a, &["name", "isDone"])),
            )
            .await
        }
        "list_tasks" => {
            let q = a
                .get("sprint")
                .and_then(Value::as_str)
                .map(|v| format!("?sprint={v}"))
                .unwrap_or_default();
            call(
                state,
                bearer,
                M::GET,
                &format!("/boards/{}/tasks{q}", s(a, "boardId")?),
                None,
            )
            .await
        }
        "get_task" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/tasks/{}", s(a, "taskId")?),
                None,
            )
            .await
        }
        "create_task" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/boards/{}/tasks", s(a, "boardId")?),
                Some(pick(
                    a,
                    &[
                        "title",
                        "description",
                        "columnId",
                        "priority",
                        "dueDate",
                        "estimate",
                        "assigneeIds",
                        "labelIds",
                    ],
                )),
            )
            .await
        }
        "update_task" => {
            call(
                state,
                bearer,
                M::PATCH,
                &format!("/tasks/{}", s(a, "taskId")?),
                Some(pick(
                    a,
                    &[
                        "title",
                        "description",
                        "priority",
                        "dueDate",
                        "estimate",
                        "assigneeIds",
                        "labelIds",
                        "sprintId",
                    ],
                )),
            )
            .await
        }
        "move_task" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/tasks/{}/move", s(a, "taskId")?),
                Some(pick(a, &["columnId", "beforeTaskId"])),
            )
            .await
        }
        "delete_task" => {
            call(
                state,
                bearer,
                M::DELETE,
                &format!("/tasks/{}", s(a, "taskId")?),
                None,
            )
            .await
        }
        "list_comments" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/tasks/{}/comments", s(a, "taskId")?),
                None,
            )
            .await
        }
        "add_comment" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/tasks/{}/comments", s(a, "taskId")?),
                Some(pick(a, &["body"])),
            )
            .await
        }
        "add_checklist_item" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/tasks/{}/checklist", s(a, "taskId")?),
                Some(pick(a, &["text"])),
            )
            .await
        }
        "set_checklist_item" => {
            call(
                state,
                bearer,
                M::PATCH,
                &format!("/checklist/{}", s(a, "itemId")?),
                Some(pick(a, &["text", "done"])),
            )
            .await
        }
        "list_labels" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/projects/{}/labels", s(a, "projectId")?),
                None,
            )
            .await
        }
        "create_label" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/projects/{}/labels", s(a, "projectId")?),
                Some(pick(a, &["name", "color"])),
            )
            .await
        }
        "list_sprints" => {
            call(
                state,
                bearer,
                M::GET,
                &format!("/boards/{}/sprints", s(a, "boardId")?),
                None,
            )
            .await
        }
        "create_sprint" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/boards/{}/sprints", s(a, "boardId")?),
                Some(pick(a, &["name", "goal"])),
            )
            .await
        }
        "start_sprint" => {
            call(
                state,
                bearer,
                M::POST,
                &format!("/sprints/{}/start", s(a, "sprintId")?),
                Some(pick(a, &["startDate", "endDate"])),
            )
            .await
        }
        "close_sprint" => close_sprint(state, bearer, a).await,
        "list_documents" => {
            let q = a
                .get("q")
                .and_then(Value::as_str)
                .map(|v| format!("?q={}", crate::modules::task_extras::urlencode(v)))
                .unwrap_or_default();
            call(
                state,
                bearer,
                M::GET,
                &format!("/projects/{}/documents{q}", s(a, "projectId")?),
                None,
            )
            .await
        }
        "get_document" => {
            let d = call(
                state,
                bearer,
                M::GET,
                &format!("/documents/{}?markdown=true", s(a, "documentId")?),
                None,
            )
            .await?;
            Ok(
                json!({ "id": d["id"], "title": d["title"], "version": d["version"], "markdown": d["markdown"], "canEdit": d["canEdit"] }),
            )
        }
        "create_document" => {
            let created = call(
                state,
                bearer,
                M::POST,
                &format!("/projects/{}/documents", s(a, "projectId")?),
                Some(json!({ "title": s(a, "title")? })),
            )
            .await?;
            if let Some(md) = a
                .get("markdown")
                .and_then(Value::as_str)
                .filter(|m| !m.trim().is_empty())
            {
                let id = created["id"].as_str().unwrap_or_default().to_string();
                call(
                    state,
                    bearer,
                    M::PUT,
                    &format!("/documents/{id}"),
                    Some(
                        json!({ "content": markdown_to_doc(md), "markdown": md, "baseVersion": 1 }),
                    ),
                )
                .await?;
            }
            Ok(created)
        }
        "update_document" => {
            let id = s(a, "documentId")?;
            let current = call(state, bearer, M::GET, &format!("/documents/{id}"), None).await?;
            let md = s(a, "markdown")?;
            let mut body = json!({ "content": markdown_to_doc(md), "markdown": md, "baseVersion": current["version"] });
            if let Some(t) = a.get("title") {
                body["title"] = t.clone();
            }
            call(
                state,
                bearer,
                M::PUT,
                &format!("/documents/{id}"),
                Some(body),
            )
            .await
        }
        "list_my_tasks" => {
            let inc = a
                .get("includeDone")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            call(
                state,
                bearer,
                M::GET,
                &format!("/me/tasks?includeDone={inc}"),
                None,
            )
            .await
        }
        "list_notifications" => call(state, bearer, M::GET, "/me/notifications", None).await,
        _ => Err(format!("Unknown tool: {name}")),
    }
}

/// Markdown mínimo → documento ProseMirror: títulos, listas, código y párrafos.
pub fn markdown_to_doc(md: &str) -> Value {
    fn text(t: &str) -> Vec<Value> {
        if t.is_empty() {
            vec![]
        } else {
            vec![json!({ "type": "text", "text": t })]
        }
    }
    let mut blocks: Vec<Value> = vec![];
    let mut bullets: Vec<Value> = vec![];
    let mut ordered: Vec<Value> = vec![];
    let mut code: Option<Vec<String>> = None;
    let flush = |blocks: &mut Vec<Value>, bullets: &mut Vec<Value>, ordered: &mut Vec<Value>| {
        if !bullets.is_empty() {
            blocks.push(json!({ "type": "bulletList", "content": std::mem::take(bullets) }));
        }
        if !ordered.is_empty() {
            blocks.push(json!({ "type": "orderedList", "content": std::mem::take(ordered) }));
        }
    };
    let item = |t: &str| json!({ "type": "listItem", "content": [{ "type": "paragraph", "content": text(t) }] });
    for line in md.lines() {
        if let Some(buf) = code.as_mut() {
            if line.trim_start().starts_with("```") {
                blocks.push(json!({ "type": "codeBlock", "content": text(&buf.join("\n")) }));
                code = None;
            } else {
                buf.push(line.to_string());
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            flush(&mut blocks, &mut bullets, &mut ordered);
            code = Some(vec![]);
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if !ordered.is_empty() {
                flush(&mut blocks, &mut bullets, &mut ordered);
            }
            bullets.push(item(rest));
        } else if trimmed
            .split_once(". ")
            .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            if !bullets.is_empty() {
                flush(&mut blocks, &mut bullets, &mut ordered);
            }
            ordered.push(item(trimmed.split_once(". ").map(|x| x.1).unwrap_or("")));
        } else {
            flush(&mut blocks, &mut bullets, &mut ordered);
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=3).contains(&level) && trimmed.chars().nth(level) == Some(' ') {
                blocks.push(json!({ "type": "heading", "attrs": { "level": level }, "content": text(trimmed[level + 1..].trim()) }));
            } else if !trimmed.is_empty() {
                blocks.push(json!({ "type": "paragraph", "content": text(trimmed) }));
            }
        }
    }
    flush(&mut blocks, &mut bullets, &mut ordered);
    if let Some(buf) = code {
        blocks.push(json!({ "type": "codeBlock", "content": text(&buf.join("\n")) }));
    }
    json!({ "type": "doc", "content": blocks })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

async fn handle(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> ApiResult<Response> {
    // Un token personal solo vale si el espacio no apagó las integraciones.
    if let Some(organization) = user.scope_organization {
        let (enabled,): (bool,) =
            sqlx::query_as("select mcp_enabled from organizations where id = $1")
                .bind(organization)
                .fetch_one(&state.db)
                .await?;
        if !enabled {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "MCP_DISABLED",
                "This organization turned integrations off",
            ));
        }
    }
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(ApiError::unauthorized)?
        .to_string();
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let reply = match method {
        "initialize" => json!({ "jsonrpc": "2.0", "id": id, "result": {
            "protocolVersion": PROTOCOL,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "praxis", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Praxis project manager. Start with list_organizations, then list_projects, list_boards and list_tasks. Delete tools are irreversible: confirm with your user first."
        }}),
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => {
            json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": TOOLS.iter().map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": schema(t) })).collect::<Vec<_>>() }})
        }
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (text, is_error) = match run_tool(&state, &bearer, name, &args).await {
                Ok(v) => (serde_json::to_string(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [{ "type": "text", "text": text }], "isError": is_error } })
        }
        m if m.starts_with("notifications/") => return Ok(StatusCode::ACCEPTED.into_response()),
        _ => rpc_error(id, -32601, "Method not found"),
    };
    Ok(Json(reply).into_response())
}

pub fn router() -> Router<AppState> {
    Router::new().route("/mcp", post(handle))
}
