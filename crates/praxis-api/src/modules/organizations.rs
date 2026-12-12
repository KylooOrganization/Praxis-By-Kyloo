//! Espacios y sus miembros.

use axum::{
    extract::{Path, State},
    routing::{get, patch},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    access::{self, OrganizationRole},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
    util::{random_suffix, slugify},
};

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrganizationSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    /// `PERSONAL` (la de cada cuenta) o `TEAM`.
    pub kind: String,
    pub icon_key: Option<String>,
    pub color: Option<String>,
    pub image_url: Option<String>,
    pub role: String,
    pub sees_all_projects: bool,
    pub mcp_enabled: bool,
    pub member_count: i64,
    pub project_count: i64,
}

const ORGANIZATION_SELECT: &str = "select s.id, s.name, s.slug, case when s.personal then 'PERSONAL' else 'TEAM' end as kind, s.icon_key, s.color, (select '/api/organizations/' || s.id || '/image?v=' || extract(epoch from i.updated_at)::bigint from entity_images i where i.kind = 'organization' and i.entity_id = s.id) as image_url, sm.role, sm.sees_all_projects, s.mcp_enabled,
    (select count(*) from organization_members x where x.organization_id = s.id) as member_count,
    (select count(*) from projects p where p.organization_id = s.id and not p.archived) as project_count
    from organizations s join organization_members sm on sm.organization_id = s.id and sm.user_id = $1";

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<OrganizationSummary>>> {
    let rows: Vec<OrganizationSummary> = sqlx::query_as(&format!(
        "{ORGANIZATION_SELECT} where ($2::uuid is null or s.id = $2) order by s.created_at"
    ))
    .bind(user.id)
    .bind(user.scope_organization)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateSpace {
    name: String,
}

fn valid_name(name: &str, max: usize) -> ApiResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > max {
        return Err(ApiError::validation(format!(
            "Name must be 1-{max} characters"
        )));
    }
    Ok(n.to_string())
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<CreateSpace>,
) -> ApiResult<Json<OrganizationSummary>> {
    if user.scope_organization.is_some() {
        return Err(ApiError::forbidden(
            "Personal tokens cannot create organizations",
        ));
    }
    let name = valid_name(&b.name, 60)?;
    let base = slugify(&name);
    let mut slug = base.clone();
    let id = loop {
        let res: Result<(Uuid,), sqlx::Error> = sqlx::query_as(
            "insert into organizations (name, slug, created_by) values ($1, $2, $3) returning id",
        )
        .bind(&name)
        .bind(&slug)
        .bind(user.id)
        .fetch_one(&state.db)
        .await;
        match res {
            Ok((id,)) => break id,
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                slug = format!("{base}-{}", random_suffix())
            }
            Err(e) => return Err(e.into()),
        }
    };
    sqlx::query("insert into organization_members (organization_id, user_id, role) values ($1, $2, 'owner')")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    get_one(State(state), user, Path(id)).await
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OrganizationSummary>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Member).await?;
    let row: OrganizationSummary =
        sqlx::query_as(&format!("{ORGANIZATION_SELECT} where s.id = $2"))
            .bind(user.id)
            .bind(id)
            .fetch_one(&state.db)
            .await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateSpace {
    name: Option<String>,
    mcp_enabled: Option<bool>,
    icon_key: Option<Option<String>>,
    color: Option<Option<String>>,
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<UpdateSpace>,
) -> ApiResult<Json<OrganizationSummary>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Admin).await?;
    let name = b.name.as_deref().map(|n| valid_name(n, 60)).transpose()?;
    sqlx::query("update organizations set name = coalesce($2, name), mcp_enabled = coalesce($3, mcp_enabled),
            icon_key = case when $4 then $5 else icon_key end, color = case when $6 then $7 else color end, updated_at = now() where id = $1")
        .bind(id)
        .bind(name)
        .bind(b.mcp_enabled)
        .bind(b.icon_key.is_some())
        .bind(b.icon_key.flatten())
        .bind(b.color.is_some())
        .bind(b.color.flatten())
        .execute(&state.db)
        .await?;
    state.events.emit(
        "organization.updated",
        json!({ "organizationId": id }),
        access::organization_audience(&state.db, id).await,
    );
    get_one(State(state), user, Path(id)).await
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Owner).await?;
    let (personal,): (bool,) = sqlx::query_as("select personal from organizations where id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    if personal {
        return Err(ApiError::forbidden(
            "The personal organization cannot be deleted",
        ));
    }
    let audience = access::organization_audience(&state.db, id).await;
    sqlx::query("delete from organizations where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    state.events.emit(
        "organization.deleted",
        json!({ "organizationId": id }),
        audience,
    );
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrganizationMember {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub role: String,
    pub sees_all_projects: bool,
    pub joined_at: DateTime<Utc>,
}

async fn members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<OrganizationMember>>> {
    access::require_organization(&state.db, &user, id, OrganizationRole::Member).await?;
    let rows: Vec<OrganizationMember> = sqlx::query_as(
        "select u.id as user_id, u.name, u.email, u.avatar_url, sm.role, sm.sees_all_projects, sm.joined_at
         from organization_members sm join users u on u.id = sm.user_id
         where sm.organization_id = $1
         order by case sm.role when 'owner' then 0 when 'admin' then 1 else 2 end, lower(u.name)",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateMember {
    role: Option<String>,
    sees_all_projects: Option<bool>,
}

async fn update_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((organization_id, target)): Path<(Uuid, Uuid)>,
    Json(b): Json<UpdateMember>,
) -> ApiResult<Json<serde_json::Value>> {
    let mine =
        access::require_organization(&state.db, &user, organization_id, OrganizationRole::Admin)
            .await?;
    let current: Option<(String,)> = sqlx::query_as(
        "select role from organization_members where organization_id = $1 and user_id = $2",
    )
    .bind(organization_id)
    .bind(target)
    .fetch_optional(&state.db)
    .await?;
    let (current_role,) = current.ok_or_else(ApiError::not_found)?;
    let current_role = OrganizationRole::parse(&current_role).unwrap_or(OrganizationRole::Member);
    if current_role >= mine && target != user.id {
        return Err(ApiError::forbidden(
            "You cannot change someone with the same or higher role",
        ));
    }
    if let Some(role) = &b.role {
        // Cambiar papeles es cosa del propietario. `owner` transfiere la propiedad.
        if mine != OrganizationRole::Owner {
            return Err(ApiError::forbidden("Only the owner can change roles"));
        }
        if !matches!(role.as_str(), "admin" | "member" | "owner") {
            return Err(ApiError::validation("Unknown role"));
        }
        if target == user.id {
            return Err(ApiError::bad_request("You cannot change your own role"));
        }
        if role == "owner" {
            sqlx::query("update organization_members set role = 'admin' where organization_id = $1 and user_id = $2")
                .bind(organization_id)
                .bind(user.id)
                .execute(&state.db)
                .await?;
        }
        sqlx::query(
            "update organization_members set role = $3 where organization_id = $1 and user_id = $2",
        )
        .bind(organization_id)
        .bind(target)
        .bind(role)
        .execute(&state.db)
        .await?;
    }
    if let Some(all) = b.sees_all_projects {
        sqlx::query("update organization_members set sees_all_projects = $3 where organization_id = $1 and user_id = $2")
            .bind(organization_id)
            .bind(target)
            .bind(all)
            .execute(&state.db)
            .await?;
    }
    state.events.emit(
        "organization.members",
        json!({ "organizationId": organization_id }),
        access::organization_audience(&state.db, organization_id).await,
    );
    Ok(Json(json!({ "ok": true })))
}

async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((organization_id, target)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<serde_json::Value>> {
    let mine =
        access::require_organization(&state.db, &user, organization_id, OrganizationRole::Member)
            .await?;
    let current: Option<(String,)> = sqlx::query_as(
        "select role from organization_members where organization_id = $1 and user_id = $2",
    )
    .bind(organization_id)
    .bind(target)
    .fetch_optional(&state.db)
    .await?;
    let (current_role,) = current.ok_or_else(ApiError::not_found)?;
    let current_role = OrganizationRole::parse(&current_role).unwrap_or(OrganizationRole::Member);
    if target == user.id {
        if current_role == OrganizationRole::Owner {
            return Err(ApiError::conflict(
                "OWNER_CANNOT_LEAVE",
                "Transfer ownership before leaving",
            ));
        }
    } else {
        if mine < OrganizationRole::Admin {
            return Err(ApiError::forbidden("Only admins can remove members"));
        }
        if current_role >= mine {
            return Err(ApiError::forbidden(
                "You cannot remove someone with the same or higher role",
            ));
        }
    }
    let audience = access::organization_audience(&state.db, organization_id).await;
    let mut tx = state.db.begin().await?;
    sqlx::query("delete from project_members where user_id = $2 and project_id in (select id from projects where organization_id = $1)")
        .bind(organization_id)
        .bind(target)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from organization_members where organization_id = $1 and user_id = $2")
        .bind(organization_id)
        .bind(target)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    state.events.emit(
        "organization.members",
        json!({ "organizationId": organization_id }),
        audience,
    );
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/organizations", get(list).post(create))
        .route(
            "/organizations/{id}",
            get(get_one).patch(update).delete(remove),
        )
        .route("/organizations/{id}/members", get(members))
        .route(
            "/organizations/{id}/members/{user_id}",
            patch(update_member).delete(remove_member),
        )
}
