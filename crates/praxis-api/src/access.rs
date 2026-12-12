//! Permisos: una sola función resuelve `(persona, proyecto) → papel`.
//!
//! Orden de resolución:
//! 1. Propietario o administrador del espacio → `Admin` en todos los proyectos del espacio
//!    (si no, un proyecto podría quedar sin nadie que lo administre).
//! 2. Miembro del proyecto → su papel.
//! 3. Miembro del espacio con «ve todos los proyectos» → `Viewer`.
//! 4. Nada → el proyecto «no existe» (404, para no revelar que existe).

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Viewer,
    Commenter,
    Editor,
    Admin,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "viewer" => Some(Role::Viewer),
            "commenter" => Some(Role::Commenter),
            "editor" => Some(Role::Editor),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Commenter => "commenter",
            Role::Editor => "editor",
            Role::Admin => "admin",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrganizationRole {
    Member,
    Admin,
    Owner,
}

impl OrganizationRole {
    pub fn parse(s: &str) -> Option<OrganizationRole> {
        match s {
            "member" => Some(OrganizationRole::Member),
            "admin" => Some(OrganizationRole::Admin),
            "owner" => Some(OrganizationRole::Owner),
            _ => None,
        }
    }
}

pub struct ProjectAccess {
    pub organization_id: Uuid,
    pub role: Role,
    pub archived: bool,
}

#[derive(sqlx::FromRow)]
struct AccessRow {
    organization_id: Uuid,
    archived: bool,
    project_role: Option<String>,
    organization_role: Option<String>,
    sees_all_projects: Option<bool>,
}

/// La regla de resolución, sin tocar la base: la usan `project_access` y los listados.
pub fn effective_role(
    organization_role: Option<&str>,
    project_role: Option<&str>,
    sees_all: Option<bool>,
) -> Option<Role> {
    let organization_role = organization_role.and_then(OrganizationRole::parse);
    if matches!(
        organization_role,
        Some(OrganizationRole::Owner | OrganizationRole::Admin)
    ) {
        Some(Role::Admin)
    } else if let Some(r) = project_role.and_then(Role::parse) {
        Some(r)
    } else if organization_role.is_some() && sees_all.unwrap_or(true) {
        Some(Role::Viewer)
    } else {
        None
    }
}

/// Papel efectivo, o `None` si la persona no puede ver el proyecto.
pub async fn project_access(
    db: &PgPool,
    user: &AuthUser,
    project_id: Uuid,
) -> ApiResult<Option<ProjectAccess>> {
    let row: Option<AccessRow> = sqlx::query_as(
        "select p.organization_id, p.archived, pm.role as project_role, sm.role as organization_role, sm.sees_all_projects
         from projects p
         left join project_members pm on pm.project_id = p.id and pm.user_id = $2
         left join organization_members sm on sm.organization_id = p.organization_id and sm.user_id = $2
         where p.id = $1",
    )
    .bind(project_id)
    .bind(user.id)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    // Un token personal solo alcanza su espacio.
    if user
        .scope_organization
        .is_some_and(|s| s != row.organization_id)
    {
        return Ok(None);
    }
    let role = effective_role(
        row.organization_role.as_deref(),
        row.project_role.as_deref(),
        row.sees_all_projects,
    );
    Ok(role.map(|role| ProjectAccess {
        organization_id: row.organization_id,
        role,
        archived: row.archived,
    }))
}

/// Exige al menos `min` en el proyecto. 404 si no lo ve; 403 si lo ve pero no alcanza.
/// Un proyecto archivado solo admite lectura.
pub async fn require(
    db: &PgPool,
    user: &AuthUser,
    project_id: Uuid,
    min: Role,
) -> ApiResult<ProjectAccess> {
    let access = project_access(db, user, project_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if access.role < min {
        return Err(ApiError::forbidden(
            "Your role in this project does not allow this",
        ));
    }
    if access.archived && min > Role::Viewer {
        return Err(ApiError::new(
            axum::http::StatusCode::FORBIDDEN,
            "PROJECT_ARCHIVED",
            "This project is archived",
        ));
    }
    Ok(access)
}

/// Igual que `require`, pero deja pasar escrituras en un proyecto archivado (para desarchivarlo).
pub async fn require_even_archived(
    db: &PgPool,
    user: &AuthUser,
    project_id: Uuid,
    min: Role,
) -> ApiResult<ProjectAccess> {
    let access = project_access(db, user, project_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if access.role < min {
        return Err(ApiError::forbidden(
            "Your role in this project does not allow this",
        ));
    }
    Ok(access)
}

pub async fn organization_role(
    db: &PgPool,
    user: &AuthUser,
    organization_id: Uuid,
) -> ApiResult<Option<OrganizationRole>> {
    if user
        .scope_organization
        .is_some_and(|s| s != organization_id)
    {
        return Ok(None);
    }
    let row: Option<(String,)> = sqlx::query_as(
        "select role from organization_members where organization_id = $1 and user_id = $2",
    )
    .bind(organization_id)
    .bind(user.id)
    .fetch_optional(db)
    .await?;
    Ok(row.and_then(|(r,)| OrganizationRole::parse(&r)))
}

pub async fn require_organization(
    db: &PgPool,
    user: &AuthUser,
    organization_id: Uuid,
    min: OrganizationRole,
) -> ApiResult<OrganizationRole> {
    let role = organization_role(db, user, organization_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if role < min {
        return Err(ApiError::forbidden(
            "Your role in this organization does not allow this",
        ));
    }
    Ok(role)
}

/// Personas que ven un proyecto: a ellas se les avisa en tiempo real de sus cambios.
pub async fn project_audience(db: &PgPool, project_id: Uuid) -> Vec<Uuid> {
    sqlx::query_as::<_, (Uuid,)>(
        "select user_id from project_members where project_id = $1
         union
         select sm.user_id from organization_members sm join projects p on p.organization_id = sm.organization_id
         where p.id = $1 and (sm.role in ('owner','admin') or sm.sees_all_projects)",
    )
    .bind(project_id)
    .fetch_all(db)
    .await
    .map(|rows| rows.into_iter().map(|(u,)| u).collect())
    .unwrap_or_default()
}

pub async fn organization_audience(db: &PgPool, organization_id: Uuid) -> Vec<Uuid> {
    sqlx::query_as::<_, (Uuid,)>(
        "select user_id from organization_members where organization_id = $1",
    )
    .bind(organization_id)
    .fetch_all(db)
    .await
    .map(|rows| rows.into_iter().map(|(u,)| u).collect())
    .unwrap_or_default()
}

// Resolución de recursos hijos a su proyecto.

pub async fn project_of_board(db: &PgPool, board_id: Uuid) -> ApiResult<Uuid> {
    let r: Option<(Uuid,)> = sqlx::query_as("select project_id from boards where id = $1")
        .bind(board_id)
        .fetch_optional(db)
        .await?;
    r.map(|(p,)| p).ok_or_else(ApiError::not_found)
}

pub async fn project_of_task(db: &PgPool, task_id: Uuid) -> ApiResult<Uuid> {
    let r: Option<(Uuid,)> = sqlx::query_as("select project_id from tasks where id = $1")
        .bind(task_id)
        .fetch_optional(db)
        .await?;
    r.map(|(p,)| p).ok_or_else(ApiError::not_found)
}

pub async fn project_of_document(db: &PgPool, doc_id: Uuid) -> ApiResult<Uuid> {
    let r: Option<(Uuid,)> = sqlx::query_as("select project_id from documents where id = $1")
        .bind(doc_id)
        .fetch_optional(db)
        .await?;
    r.map(|(p,)| p).ok_or_else(ApiError::not_found)
}
