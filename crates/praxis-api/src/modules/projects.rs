//! Proyectos y sus miembros.

use axum::{
    extract::{Path, State},
    routing::{get, patch, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::types::Json as SqlJson;
use uuid::Uuid;

use crate::{
    access::{self, effective_role, OrganizationRole, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    modules::notifications::notify,
    state::AppState,
    util::{random_suffix, slugify},
};

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: Uuid,
    organization_id: Uuid,
    name: String,
    slug: String,
    description: String,
    icon_key: Option<String>,
    color: Option<String>,
    image_url: Option<String>,
    archived: bool,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    organization_role: Option<String>,
    sees_all_projects: Option<bool>,
    project_role: Option<String>,
    member_count: i64,
    board_count: i64,
    members: SqlJson<Vec<MemberRef>>,
}

#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberRef {
    user_id: Uuid,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    id: Uuid,
    organization_id: Uuid,
    name: String,
    slug: String,
    description: String,
    icon_key: Option<String>,
    color: Option<String>,
    image_url: Option<String>,
    archived: bool,
    /// Quien lo creó. `None` si esa cuenta ya no existe.
    owner_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    /// Tu papel efectivo aquí. Si no eres miembro y el espacio te deja verlo, `viewer`.
    my_role: Role,
    /// `true` si perteneces al proyecto (y no solo lo ves por el ajuste del espacio).
    is_member: bool,
    member_count: i64,
    board_count: i64,
    /// Los cuatro primeros miembros, para pintar las caras en la rejilla.
    members: Vec<MemberRef>,
}

const PROJECT_SELECT: &str = "select p.id, p.organization_id, p.name, p.slug, p.description, p.icon_key, p.color, p.archived, p.created_by, p.created_at,
    (select '/api/projects/' || p.id || '/image?v=' || extract(epoch from i.updated_at)::bigint from entity_images i where i.kind = 'project' and i.entity_id = p.id) as image_url,
    sm.role as organization_role, sm.sees_all_projects, pm.role as project_role,
    (select count(*) from project_members x where x.project_id = p.id) as member_count,
    (select count(*) from boards b where b.project_id = p.id) as board_count,
    coalesce((select json_agg(json_build_object('userId', user_id)) from (select user_id from project_members x where x.project_id = p.id order by joined_at limit 4) q), '[]'::json) as members
    from projects p
    left join organization_members sm on sm.organization_id = p.organization_id and sm.user_id = $1
    left join project_members pm on pm.project_id = p.id and pm.user_id = $1";

fn summarize(r: ProjectRow) -> Option<ProjectSummary> {
    let my_role = effective_role(
        r.organization_role.as_deref(),
        r.project_role.as_deref(),
        r.sees_all_projects,
    )?;
    Some(ProjectSummary {
        id: r.id,
        organization_id: r.organization_id,
        name: r.name,
        slug: r.slug,
        description: r.description,
        icon_key: r.icon_key,
        color: r.color,
        image_url: r.image_url,
        archived: r.archived,
        owner_id: r.created_by,
        created_at: r.created_at,
        my_role,
        is_member: r.project_role.is_some(),
        member_count: r.member_count,
        board_count: r.board_count,
        members: r.members.0,
    })
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectSummary>>> {
    access::require_organization(&state.db, &user, organization_id, OrganizationRole::Member)
        .await?;
    let rows: Vec<ProjectRow> = sqlx::query_as(&format!(
        "{PROJECT_SELECT} where p.organization_id = $2 order by p.archived, lower(p.name)"
    ))
    .bind(user.id)
    .bind(organization_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows.into_iter().filter_map(summarize).collect()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    organization_id: Option<Uuid>,
    search: Option<String>,
    page: Option<i64>,
    limit: Option<i64>,
}

#[derive(Serialize)]
struct Page<T> {
    items: Vec<T>,
    total: usize,
}

/// `GET /projects`: los que ves, de una organización o de todas las tuyas, con búsqueda y página.
async fn list_visible(
    State(state): State<AppState>,
    user: AuthUser,
    axum::extract::Query(q): axum::extract::Query<ListQuery>,
) -> ApiResult<Json<Page<ProjectSummary>>> {
    if let Some(id) = q.organization_id {
        access::require_organization(&state.db, &user, id, OrganizationRole::Member).await?;
    }
    let rows: Vec<ProjectRow> = sqlx::query_as(&format!(
        "{PROJECT_SELECT} where ($2::uuid is null or p.organization_id = $2)
           and ($3::uuid is null or p.organization_id = $3)
           and ($4::text is null or p.name ilike '%' || $4 || '%')
         order by p.archived, lower(p.name)"
    ))
    .bind(user.id)
    .bind(q.organization_id)
    .bind(user.scope_organization)
    .bind(q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_all(&state.db)
    .await?;
    let all: Vec<ProjectSummary> = rows.into_iter().filter_map(summarize).collect();
    let total = all.len();
    let limit = q.limit.unwrap_or(24).clamp(1, 100) as usize;
    let skip = (q.page.unwrap_or(1).max(1) as usize - 1) * limit;
    Ok(Json(Page {
        items: all.into_iter().skip(skip).take(limit).collect(),
        total,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateFlat {
    organization_id: Uuid,
    name: String,
    description: Option<String>,
}

async fn create_flat(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<CreateFlat>,
) -> ApiResult<Json<ProjectSummary>> {
    create(
        State(state),
        user,
        Path(b.organization_id),
        Json(CreateProject {
            name: b.name,
            description: b.description,
        }),
    )
    .await
}

/// Acepta el UUID o el slug que va en la URL de la pantalla. Es la única ruta que traduce el slug:
/// todo lo anidado espera el UUID.
async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> ApiResult<Json<ProjectSummary>> {
    let id = match key.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => sqlx::query_as::<_, (Uuid,)>("select id from projects where slug = $1")
            .bind(&key)
            .fetch_optional(&state.db)
            .await?
            .map(|r| r.0)
            .ok_or_else(ApiError::not_found)?,
    };
    access::require(&state.db, &user, id, Role::Viewer).await?;
    let row: ProjectRow = sqlx::query_as(&format!("{PROJECT_SELECT} where p.id = $2"))
        .bind(user.id)
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(summarize(row).ok_or_else(ApiError::not_found)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateProject {
    name: String,
    description: Option<String>,
}

fn valid_name(name: &str) -> ApiResult<String> {
    let n = name.trim();
    if n.chars().count() < 2 || n.chars().count() > 80 {
        return Err(ApiError::validation("Name must be 2-80 characters"));
    }
    Ok(n.to_string())
}

/// Columnas con las que nace un tablero: (nombre, color, ¿cierra el trabajo?).
pub const DEFAULT_COLUMNS: [(&str, &str, bool); 3] = [
    ("To do", "info", false),
    ("In progress", "warning", false),
    ("Done", "success", true),
];

/// Lo que se guarda como nombre es dato del usuario y no pasa por el catálogo de textos, así que
/// el único momento de acertar con el idioma es el de crearlo: se usa el idioma de quien lo crea.
pub fn default_names(locale: &str) -> (&'static str, [&'static str; 3]) {
    if locale.starts_with("es") {
        ("Principal", ["Por hacer", "En curso", "Hecho"])
    } else {
        ("Main", ["To do", "In progress", "Done"])
    }
}

pub async fn user_locale(db: &sqlx::PgPool, user_id: Uuid) -> String {
    sqlx::query_as::<_, (String,)>("select locale from users where id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await
        .ok()
        .flatten()
        .map(|r| r.0)
        .unwrap_or_default()
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(organization_id): Path<Uuid>,
    Json(b): Json<CreateProject>,
) -> ApiResult<Json<ProjectSummary>> {
    access::require_organization(&state.db, &user, organization_id, OrganizationRole::Member)
        .await?;
    let name = valid_name(&b.name)?;
    let description = b.description.unwrap_or_default();
    let base = slugify(&name);
    let mut slug = base.clone();
    let mut tx = state.db.begin().await?;
    let id = loop {
        let res: Result<(Uuid,), sqlx::Error> = sqlx::query_as(
            "insert into projects (organization_id, name, slug, description, created_by) values ($1,$2,$3,$4,$5) returning id",
        )
        .bind(organization_id)
        .bind(&name)
        .bind(&slug)
        .bind(&description)
        .bind(user.id)
        .fetch_one(&mut *tx)
        .await;
        match res {
            Ok((id,)) => break id,
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                // El savepoint implícito no existe: la transacción queda abortada, así que se reintenta aparte.
                drop(tx);
                slug = format!("{base}-{}", random_suffix());
                tx = state.db.begin().await?;
            }
            Err(e) => return Err(e.into()),
        }
    };
    sqlx::query("insert into project_members (project_id, user_id, role) values ($1, $2, 'admin')")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let (board_name, col_names) = default_names(&user_locale(&state.db, user.id).await);
    let (workspace_id,): (Uuid,) = sqlx::query_as("insert into workspaces (project_id, name, kind) values ($1, 'General', 'BOARDS') returning id")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let (board_id,): (Uuid,) = sqlx::query_as(
        "insert into boards (project_id, workspace_id, name) values ($1, $2, $3) returning id",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(board_name)
    .fetch_one(&mut *tx)
    .await?;
    for (i, (_, color, done)) in DEFAULT_COLUMNS.iter().enumerate() {
        sqlx::query("insert into board_columns (board_id, name, position, color, is_done) values ($1,$2,$3,$4,$5)")
            .bind(board_id)
            .bind(col_names[i])
            .bind((i + 1) as f64 * 1024.0)
            .bind(color)
            .bind(done)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    state.events.emit(
        "project.created",
        json!({ "organizationId": organization_id, "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    get_one(State(state), user, Path(id.to_string())).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateProject {
    name: Option<String>,
    description: Option<String>,
    icon_key: Option<Option<String>>,
    color: Option<Option<String>>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateProject>,
) -> ApiResult<Json<ProjectSummary>> {
    access::require(&state.db, &user, id, Role::Admin).await?;
    let name = b.name.as_deref().map(valid_name).transpose()?;
    if name.is_none() && b.description.is_none() && b.icon_key.is_none() && b.color.is_none() {
        return Err(ApiError::bad_request("Nothing to change"));
    }
    sqlx::query("update projects set name = coalesce($2, name), description = coalesce($3, description),
            icon_key = case when $4 then $5 else icon_key end, color = case when $6 then $7 else color end, updated_at = now() where id = $1")
        .bind(id)
        .bind(name)
        .bind(b.description)
        .bind(b.icon_key.is_some())
        .bind(b.icon_key.flatten())
        .bind(b.color.is_some())
        .bind(b.color.flatten())
        .execute(&state.db)
        .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    get_one(State(state), user, Path(id.to_string())).await
}

#[derive(Deserialize)]
struct Archive {
    archived: bool,
}

async fn set_archived(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<Archive>,
) -> ApiResult<Json<ProjectSummary>> {
    access::require_even_archived(&state.db, &user, id, Role::Admin).await?;
    sqlx::query("update projects set archived = $2, updated_at = now() where id = $1")
        .bind(id)
        .bind(b.archived)
        .execute(&state.db)
        .await?;
    state.events.emit(
        "project.updated",
        json!({ "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    get_one(State(state), user, Path(id.to_string())).await
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    access::require_even_archived(&state.db, &user, id, Role::Admin).await?;
    let audience = access::project_audience(&state.db, id).await;
    sqlx::query("delete from projects where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    state
        .events
        .emit("project.deleted", json!({ "projectId": id }), audience);
    Ok(Json(json!({ "ok": true })))
}

// --- Miembros del proyecto ------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMember {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub role: String,
    pub joined_at: DateTime<Utc>,
}

async fn members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectMember>>> {
    access::require(&state.db, &user, id, Role::Viewer).await?;
    let rows: Vec<ProjectMember> = sqlx::query_as(
        "select u.id as user_id, u.name, u.email, u.avatar_url, pm.role, pm.joined_at
         from project_members pm join users u on u.id = pm.user_id
         where pm.project_id = $1
         order by case pm.role when 'admin' then 0 when 'editor' then 1 when 'commenter' then 2 else 3 end, lower(u.name)",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddMember {
    user_id: Uuid,
    role: String,
}

fn parse_role(s: &str) -> ApiResult<Role> {
    Role::parse(s).ok_or_else(|| ApiError::validation("Unknown role"))
}

/// Alta directa: solo para quien ya es miembro del espacio. Para alguien de fuera se invita.
pub async fn add_member(
    state: &AppState,
    project_id: Uuid,
    organization_id: Uuid,
    user_id: Uuid,
    role: Role,
    actor: Option<Uuid>,
) -> ApiResult<()> {
    let in_organization: Option<(i32,)> = sqlx::query_as(
        "select 1 from organization_members where organization_id = $1 and user_id = $2",
    )
    .bind(organization_id)
    .bind(user_id)
    .fetch_optional(&state.db)
    .await?;
    if in_organization.is_none() {
        return Err(ApiError::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "NOT_IN_ORGANIZATION",
            "This person is not in the organization yet: invite them",
        ));
    }
    let res = sqlx::query("insert into project_members (project_id, user_id, role) values ($1,$2,$3) on conflict do nothing")
        .bind(project_id)
        .bind(user_id)
        .bind(role.as_str())
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::conflict(
            "ALREADY_MEMBER",
            "Already a member of this project",
        ));
    }
    if actor != Some(user_id) {
        notify(
            state,
            user_id,
            "project.added",
            json!({ "projectId": project_id, "role": role.as_str(), "actorId": actor }),
        )
        .await;
    }
    state.events.emit(
        "project.members",
        json!({ "projectId": project_id }),
        access::project_audience(&state.db, project_id).await,
    );
    Ok(())
}

async fn add(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<AddMember>,
) -> ApiResult<Json<Value>> {
    let access = access::require(&state.db, &user, id, Role::Admin).await?;
    add_member(
        &state,
        id,
        access.organization_id,
        b.user_id,
        parse_role(&b.role)?,
        Some(user.id),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SetRole {
    role: String,
}

async fn set_role(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, target)): Path<(Uuid, Uuid)>,
    Json(b): Json<SetRole>,
) -> ApiResult<Json<Value>> {
    access::require(&state.db, &user, id, Role::Admin).await?;
    let role = parse_role(&b.role)?;
    let res =
        sqlx::query("update project_members set role = $3 where project_id = $1 and user_id = $2")
            .bind(id)
            .bind(target)
            .bind(role.as_str())
            .execute(&state.db)
            .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    state.events.emit(
        "project.members",
        json!({ "projectId": id }),
        access::project_audience(&state.db, id).await,
    );
    Ok(Json(json!({ "ok": true })))
}

async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, target)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Value>> {
    if target == user.id {
        access::require_even_archived(&state.db, &user, id, Role::Viewer).await?;
    } else {
        access::require(&state.db, &user, id, Role::Admin).await?;
    }
    let audience = access::project_audience(&state.db, id).await;
    // Sus tareas conservan la asignación solo si sigue siendo miembro: se la quitamos.
    sqlx::query("delete from task_assignees where user_id = $2 and task_id in (select id from tasks where project_id = $1)")
        .bind(id)
        .bind(target)
        .execute(&state.db)
        .await?;
    sqlx::query("delete from project_members where project_id = $1 and user_id = $2")
        .bind(id)
        .bind(target)
        .execute(&state.db)
        .await?;
    state
        .events
        .emit("project.members", json!({ "projectId": id }), audience);
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/projects", get(list_visible).post(create_flat))
        .route(
            "/organizations/{organization_id}/projects",
            get(list).post(create),
        )
        .route("/projects/{id}", get(get_one).patch(update).delete(remove))
        .route("/projects/{id}/archive", post(set_archived))
        .route("/projects/{id}/members", get(members).post(add))
        .route(
            "/projects/{id}/members/{user_id}",
            patch(set_role).delete(remove_member),
        )
}
