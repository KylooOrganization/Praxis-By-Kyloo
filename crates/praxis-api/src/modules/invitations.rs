//! Invitaciones a un espacio, con un proyecto opcional al que se entra a la vez.
//!
//! - Con `email`: solo la acepta quien tenga ese correo (todos los accesos llegan con correo verificado).
//! - Sin `email`: enlace compartible; vale para cualquiera hasta que caduque o se revoque.
//! - Si el correo ya es miembro del espacio y se invita a un proyecto, se le añade directamente.

use axum::{
    extract::{Path, State},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    access::{self, OrganizationRole, Role},
    auth::AuthUser,
    error::{ApiError, ApiResult},
    mailer,
    modules::{notifications::notify, projects::add_member},
    state::AppState,
    util::{sha256, valid_email},
};

const INVITATION_DAYS: i64 = 7;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateInvitation {
    email: Option<String>,
    organization_role: Option<String>,
    project_id: Option<Uuid>,
    project_role: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(organization_id): Path<Uuid>,
    Json(b): Json<CreateInvitation>,
) -> ApiResult<Json<Value>> {
    let organization_role = b.organization_role.as_deref().unwrap_or("member");
    if !matches!(organization_role, "admin" | "member") {
        return Err(ApiError::validation("Unknown organization role"));
    }
    let mine = access::organization_role(&state.db, &user, organization_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let project_role = match (&b.project_id, &b.project_role) {
        (Some(_), r) => {
            let r = r.as_deref().unwrap_or("editor");
            Some(Role::parse(r).ok_or_else(|| ApiError::validation("Unknown project role"))?)
        }
        (None, Some(_)) => return Err(ApiError::validation("projectRole needs projectId")),
        (None, None) => None,
    };
    if let Some(project_id) = b.project_id {
        let a = access::require(&state.db, &user, project_id, Role::Admin).await?;
        if a.organization_id != organization_id {
            return Err(ApiError::validation(
                "The project is not in this organization",
            ));
        }
    } else if mine < OrganizationRole::Admin {
        return Err(ApiError::forbidden(
            "Only admins can invite to the organization",
        ));
    }
    if organization_role == "admin" && mine < OrganizationRole::Owner {
        return Err(ApiError::forbidden("Only the owner can invite admins"));
    }

    let email = match b.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        Some(e) if valid_email(e) => Some(e.to_lowercase()),
        Some(_) => return Err(ApiError::validation("Invalid email")),
        None => None,
    };

    if let Some(email) = &email {
        let existing: Option<(Uuid,)> =
            sqlx::query_as("select id from users where lower(email) = $1")
                .bind(email)
                .fetch_optional(&state.db)
                .await?;
        if let Some((uid,)) = existing {
            let member: Option<(i32,)> = sqlx::query_as(
                "select 1 from organization_members where organization_id = $1 and user_id = $2",
            )
            .bind(organization_id)
            .bind(uid)
            .fetch_optional(&state.db)
            .await?;
            if member.is_some() {
                // Ya está dentro del espacio: con un proyecto de por medio, se le añade sin invitar.
                return match (b.project_id, project_role) {
                    (Some(pid), Some(role)) => {
                        add_member(&state, pid, organization_id, uid, role, Some(user.id)).await?;
                        Ok(Json(json!({ "added": true })))
                    }
                    _ => Err(ApiError::conflict(
                        "ALREADY_MEMBER",
                        "Already a member of this organization",
                    )),
                };
            }
        }
        // Reenviar sustituye a la invitación pendiente anterior.
        sqlx::query("update invitations set status = 'revoked', resolved_at = now() where organization_id = $1 and lower(email) = $2 and status = 'pending' and project_id is not distinct from $3")
            .bind(organization_id)
            .bind(email)
            .bind(b.project_id)
            .execute(&state.db)
            .await?;
    }

    let token = praxis_oidc::random_token(24);
    let (id,): (Uuid,) = sqlx::query_as(
        "insert into invitations (organization_id, project_id, project_role, organization_role, email, token_hash, invited_by, expires_at)
         values ($1,$2,$3,$4,$5,$6,$7, now() + make_interval(days => $8)) returning id",
    )
    .bind(organization_id)
    .bind(b.project_id)
    .bind(project_role.map(|r| r.as_str()))
    .bind(organization_role)
    .bind(&email)
    .bind(sha256(&token))
    .bind(user.id)
    .bind(INVITATION_DAYS as i32)
    .fetch_one(&state.db)
    .await?;

    let link = format!(
        "{}/main/organizations/invitation?token={}",
        state.config.public_url, token
    );
    if let Some(email) = &email {
        let (organization_name,): (String,) =
            sqlx::query_as("select name from organizations where id = $1")
                .bind(organization_id)
                .fetch_one(&state.db)
                .await?;
        let project_name: Option<String> = match b.project_id {
            Some(pid) => sqlx::query_as::<_, (String,)>("select name from projects where id = $1")
                .bind(pid)
                .fetch_optional(&state.db)
                .await?
                .map(|r| r.0),
            None => None,
        };
        let (inviter,): (String,) = sqlx::query_as("select name from users where id = $1")
            .bind(user.id)
            .fetch_one(&state.db)
            .await?;
        mailer::send_invitation(
            &state,
            email.clone(),
            organization_name,
            project_name,
            inviter,
            link.clone(),
        );
        // Si ya tiene cuenta, también le sale en su bandeja.
        let target: Option<(Uuid,)> =
            sqlx::query_as("select id from users where lower(email) = $1")
                .bind(email)
                .fetch_optional(&state.db)
                .await?;
        if let Some((uid,)) = target {
            notify(&state, uid, "invitation.received", json!({ "invitationId": id, "organizationId": organization_id, "projectId": b.project_id, "actorId": user.id })).await;
        }
    }
    Ok(Json(
        json!({ "id": id, "token": token, "link": link, "added": false }),
    ))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct InvitationView {
    id: Uuid,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    project_role: Option<String>,
    organization_role: String,
    email: Option<String>,
    invited_by_name: Option<String>,
    expires_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
}

const VIEW_SELECT: &str =
    "select i.id, i.organization_id, i.project_id, i.project_role, i.organization_role, i.email,
    u.name as invited_by_name, i.expires_at, i.created_at
    from invitations i left join users u on u.id = i.invited_by";

async fn list_for_organization(
    State(state): State<AppState>,
    user: AuthUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Vec<InvitationView>>> {
    access::require_organization(&state.db, &user, organization_id, OrganizationRole::Admin)
        .await?;
    let rows = sqlx::query_as(&format!("{VIEW_SELECT} where i.organization_id = $1 and i.status = 'pending' and i.expires_at > now() order by i.created_at desc"))
        .bind(organization_id)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(rows))
}

async fn list_for_project(
    State(state): State<AppState>,
    user: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<InvitationView>>> {
    access::require(&state.db, &user, project_id, Role::Admin).await?;
    let rows = sqlx::query_as(&format!("{VIEW_SELECT} where i.project_id = $1 and i.status = 'pending' and i.expires_at > now() order by i.created_at desc"))
        .bind(project_id)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(rows))
}

async fn revoke(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let inv: Option<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as("select organization_id, project_id, invited_by from invitations where id = $1 and status = 'pending'")
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let (organization_id, project_id, invited_by) = inv.ok_or_else(ApiError::not_found)?;
    let allowed = invited_by == Some(user.id)
        || access::organization_role(&state.db, &user, organization_id)
            .await?
            .is_some_and(|r| r >= OrganizationRole::Admin)
        || match project_id {
            Some(pid) => access::project_access(&state.db, &user, pid)
                .await?
                .is_some_and(|a| a.role >= Role::Admin),
            None => false,
        };
    if !allowed {
        return Err(ApiError::forbidden("You cannot revoke this invitation"));
    }
    sqlx::query("update invitations set status = 'revoked', resolved_at = now(), resolved_by = $2 where id = $1")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

// --- Vista previa y aceptación --------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct InvRow {
    id: Uuid,
    organization_id: Uuid,
    project_id: Option<Uuid>,
    project_role: Option<String>,
    organization_role: String,
    email: Option<String>,
    invited_by: Option<Uuid>,
}

async fn find_by_token(state: &AppState, token: &str) -> ApiResult<InvRow> {
    sqlx::query_as(
        "select id, organization_id, project_id, project_role, organization_role, email, invited_by from invitations
         where token_hash = $1 and status = 'pending' and expires_at > now()",
    )
    .bind(sha256(token))
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::new(axum::http::StatusCode::NOT_FOUND, "INVITATION_INVALID", "This invitation is invalid or expired"))
}

/// Pública: la pantalla de invitación la lee antes de que la persona entre.
async fn preview(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Json<Value>> {
    let inv = find_by_token(&state, &token).await?;
    let (organization,): (String,) = sqlx::query_as("select name from organizations where id = $1")
        .bind(inv.organization_id)
        .fetch_one(&state.db)
        .await?;
    let project: Option<String> = match inv.project_id {
        Some(pid) => sqlx::query_as::<_, (String,)>("select name from projects where id = $1")
            .bind(pid)
            .fetch_optional(&state.db)
            .await?
            .map(|r| r.0),
        None => None,
    };
    let inviter: Option<String> = match inv.invited_by {
        Some(uid) => sqlx::query_as::<_, (String,)>("select name from users where id = $1")
            .bind(uid)
            .fetch_optional(&state.db)
            .await?
            .map(|r| r.0),
        None => None,
    };
    Ok(Json(
        json!({ "organizationName": organization, "projectName": project, "inviterName": inviter, "restrictedToEmail": inv.email.is_some() }),
    ))
}

async fn accept_row(state: &AppState, user: &AuthUser, inv: InvRow) -> ApiResult<Json<Value>> {
    if user.scope_organization.is_some() {
        return Err(ApiError::forbidden(
            "Personal tokens cannot accept invitations",
        ));
    }
    if let Some(email) = &inv.email {
        if email.to_lowercase() != user.email.to_lowercase() {
            return Err(ApiError::new(
                axum::http::StatusCode::FORBIDDEN,
                "INVITATION_EMAIL_MISMATCH",
                "This invitation was sent to a different email",
            ));
        }
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("insert into organization_members (organization_id, user_id, role) values ($1,$2,$3) on conflict do nothing")
        .bind(inv.organization_id)
        .bind(user.id)
        .bind(&inv.organization_role)
        .execute(&mut *tx)
        .await?;
    if let (Some(pid), Some(role)) = (inv.project_id, &inv.project_role) {
        sqlx::query("insert into project_members (project_id, user_id, role) values ($1,$2,$3) on conflict do nothing")
            .bind(pid)
            .bind(user.id)
            .bind(role)
            .execute(&mut *tx)
            .await?;
    }
    // Una invitación por correo se consume; un enlace sigue valiendo hasta caducar.
    if inv.email.is_some() {
        sqlx::query("update invitations set status = 'accepted', resolved_at = now(), resolved_by = $2 where id = $1")
            .bind(inv.id)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    if let Some(inviter) = inv.invited_by {
        if inviter != user.id {
            notify(state, inviter, "invitation.accepted", json!({ "organizationId": inv.organization_id, "projectId": inv.project_id, "actorId": user.id })).await;
        }
    }
    let audience = access::organization_audience(&state.db, inv.organization_id).await;
    state.events.emit(
        "organization.members",
        json!({ "organizationId": inv.organization_id }),
        audience,
    );
    if let Some(pid) = inv.project_id {
        state.events.emit(
            "project.members",
            json!({ "projectId": pid }),
            access::project_audience(&state.db, pid).await,
        );
    }
    Ok(Json(
        json!({ "organizationId": inv.organization_id, "projectId": inv.project_id }),
    ))
}

async fn accept_by_token(
    State(state): State<AppState>,
    user: AuthUser,
    Path(token): Path<String>,
) -> ApiResult<Json<Value>> {
    let inv = find_by_token(&state, &token).await?;
    accept_row(&state, &user, inv).await
}

async fn mine(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    #[derive(Serialize, sqlx::FromRow)]
    #[serde(rename_all = "camelCase")]
    struct Mine {
        id: Uuid,
        organization_id: Uuid,
        organization_name: String,
        project_id: Option<Uuid>,
        project_name: Option<String>,
        invited_by_name: Option<String>,
        created_at: DateTime<Utc>,
    }
    let rows: Vec<Mine> = sqlx::query_as(
        "select i.id, i.organization_id, s.name as organization_name, i.project_id, p.name as project_name,
                u.name as invited_by_name, i.created_at
         from invitations i
         join organizations s on s.id = i.organization_id
         left join projects p on p.id = i.project_id
         left join users u on u.id = i.invited_by
         where lower(i.email) = lower($1) and i.status = 'pending' and i.expires_at > now()
         order by i.created_at desc",
    )
    .bind(&user.email)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!(rows)))
}

async fn accept_mine(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let inv: Option<InvRow> = sqlx::query_as(
        "select id, organization_id, project_id, project_role, organization_role, email, invited_by from invitations
         where id = $1 and status = 'pending' and expires_at > now() and lower(email) = lower($2)",
    )
    .bind(id)
    .bind(&user.email)
    .fetch_optional(&state.db)
    .await?;
    accept_row(&state, &user, inv.ok_or_else(ApiError::not_found)?).await
}

async fn reject_mine(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let res = sqlx::query("update invitations set status = 'rejected', resolved_at = now(), resolved_by = $2 where id = $1 and status = 'pending' and lower(email) = lower($3)")
        .bind(id)
        .bind(user.id)
        .bind(&user.email)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/organizations/{organization_id}/invitations",
            get(list_for_organization).post(create),
        )
        .route("/projects/{project_id}/invitations", get(list_for_project))
        .route("/invitations/{id}", delete(revoke))
        .route("/invitations/preview/{token}", get(preview))
        .route("/invitations/accept/{token}", post(accept_by_token))
        .route("/me/invitations", get(mine))
        .route("/me/invitations/{id}/accept", post(accept_mine))
        .route("/me/invitations/{id}/reject", post(reject_mine))
}
