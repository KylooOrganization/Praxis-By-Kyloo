//! Chat: un canal por proyecto y conversaciones privadas entre personas que comparten organización.
//!
//! Las dos clases de canal se sirven con las mismas rutas bajo dos prefijos:
//! `/projects/{project_id}/chat/…` y `/me/chats/{peer_id}/…`. El extractor [`Chan`] resuelve el canal
//! (creándolo la primera vez) y comprueba si quien llama puede entrar y escribir; los manejadores
//! no saben de cuál de los dos se trata.

use std::collections::HashMap;

use axum::{
    body::Body,
    extract::{FromRequestParts, Multipart, Path, Query, State},
    http::{header, request::Parts, HeaderValue},
    response::Response,
    routing::{delete, get, post},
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
    modules::{push, task_extras::urlencode},
    state::AppState,
};

const MAX_BODY: usize = 4000;
const MAX_FILE: usize = 10 * 1024 * 1024;

#[derive(sqlx::FromRow, Clone)]
pub struct Channel {
    pub id: Uuid,
    pub kind: String,
    pub project_id: Option<Uuid>,
}

async fn shares_organization(state: &AppState, a: Uuid, b: Uuid) -> ApiResult<bool> {
    let r: Option<(i32,)> = sqlx::query_as("select 1 from organization_members x join organization_members y on y.organization_id = x.organization_id where x.user_id = $1 and y.user_id = $2 limit 1")
        .bind(a)
        .bind(b)
        .fetch_optional(&state.db)
        .await?;
    Ok(r.is_some())
}

/// El canal de la ruta, ya resuelto y comprobado, y si quien llama puede escribir en él.
pub struct Chan {
    pub channel: Channel,
    pub can_write: bool,
    /// El otro extremo, solo en privados.
    pub peer: Option<Uuid>,
}

impl FromRequestParts<AppState> for Chan {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let Path(params): Path<HashMap<String, String>> = Path::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::validation("Invalid path"))?;
        if let Some(project_id) = params.get("project_id") {
            let project_id: Uuid = project_id
                .parse()
                .map_err(|_| ApiError::validation("Invalid project"))?;
            let a = access::project_access(&state.db, &user, project_id)
                .await?
                .ok_or_else(ApiError::not_found)?;
            sqlx::query("insert into chat_channels (kind, project_id) values ('project', $1) on conflict (project_id) where kind = 'project' do nothing")
                .bind(project_id)
                .execute(&state.db)
                .await?;
            let (id,): (Uuid,) = sqlx::query_as(
                "select id from chat_channels where kind = 'project' and project_id = $1",
            )
            .bind(project_id)
            .fetch_one(&state.db)
            .await?;
            sqlx::query("insert into chat_channel_members (channel_id, user_id) values ($1,$2) on conflict do nothing").bind(id).bind(user.id).execute(&state.db).await?;
            return Ok(Chan {
                channel: Channel {
                    id,
                    kind: "project".into(),
                    project_id: Some(project_id),
                },
                can_write: a.role >= Role::Commenter && !a.archived,
                peer: None,
            });
        }
        let peer: Uuid = params
            .get("peer_id")
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| ApiError::validation("Invalid person"))?;
        if user.scope_organization.is_some() {
            return Err(ApiError::not_found());
        }
        if peer == user.id {
            return Err(ApiError::validation("You cannot chat with yourself"));
        }
        let shared = shares_organization(state, user.id, peer).await?;
        let (lo, hi) = if user.id < peer {
            (user.id, peer)
        } else {
            (peer, user.id)
        };
        let key = format!("{lo}:{hi}");
        let existing: Option<(Uuid,)> =
            sqlx::query_as("select id from chat_channels where direct_key = $1")
                .bind(&key)
                .fetch_optional(&state.db)
                .await?;
        let id = match existing {
            Some((id,)) => id,
            None if shared => {
                sqlx::query("insert into chat_channels (kind, direct_key) values ('direct', $1) on conflict (direct_key) do nothing").bind(&key).execute(&state.db).await?;
                let (id,): (Uuid,) =
                    sqlx::query_as("select id from chat_channels where direct_key = $1")
                        .bind(&key)
                        .fetch_one(&state.db)
                        .await?;
                id
            }
            None => return Err(ApiError::not_found()),
        };
        // Un chat que se «borró» para mí vuelve a mi lista en cuanto lo abro.
        for u in [lo, hi] {
            sqlx::query("insert into chat_channel_members (channel_id, user_id) values ($1,$2) on conflict do nothing").bind(id).bind(u).execute(&state.db).await?;
        }
        Ok(Chan {
            channel: Channel {
                id,
                kind: "direct".into(),
                project_id: None,
            },
            can_write: shared,
            peer: Some(peer),
        })
    }
}

async fn audience(state: &AppState, ch: &Channel) -> Vec<Uuid> {
    match ch.project_id {
        Some(pid) => access::project_audience(&state.db, pid).await,
        None => sqlx::query_as::<_, (Uuid,)>(
            "select user_id from chat_channel_members where channel_id = $1",
        )
        .bind(ch.id)
        .fetch_all(&state.db)
        .await
        .map(|r| r.into_iter().map(|(u,)| u).collect())
        .unwrap_or_default(),
    }
}

// --- Mensajes ---------------------------------------------------------------------------------

/// Un mensaje, ya con la forma que lee la pantalla.
const MESSAGE_SELECT: &str = "select json_build_object(
    'id', m.id, 'channelId', m.channel_id, 'authorId', m.author_id,
    'body', case when m.deleted_at is null then m.body else '' end,
    'createdAt', m.created_at, 'editedAt', m.edited_at, 'deletedAt', m.deleted_at,
    'pinnedAt', m.pinned_at, 'pinnedById', m.pinned_by, 'visibleEnChat', not m.in_thread, 'origin', 'USER', 'originMeta', null,
    'replyTo', case when r.id is null then null else json_build_object(
        'id', r.id, 'authorId', r.author_id,
        'body', case when r.deleted_at is null then left(r.body, 140) else '' end, 'deletedAt', r.deleted_at,
        'attachments', coalesce((select json_agg(json_build_object('mimeType', a.mime_type)) from chat_attachments a where a.message_id = r.id), '[]'::json)) end,
    '_count', json_build_object('replies', (select count(*) from chat_messages x where x.reply_to = m.id and x.deleted_at is null)),
    'reactions', coalesce((select json_agg(json_build_object('messageId', c.message_id, 'userId', c.user_id, 'emoji', c.emoji)) from chat_reactions c where c.message_id = m.id), '[]'::json),
    'attachments', coalesce((select json_agg(json_build_object('id', a.id, 'channelId', m.channel_id, 'messageId', a.message_id, 'filename', a.filename,
        'mimeType', a.mime_type, 'size', a.size_bytes, 'uploadedBy', a.uploaded_by, 'createdAt', a.created_at))
        from chat_attachments a where a.message_id = m.id and m.deleted_at is null), '[]'::json)
  ) as j
  from chat_messages m left join chat_messages r on r.id = m.reply_to";

async fn message_json(state: &AppState, id: Uuid) -> ApiResult<Value> {
    let (j,): (Value,) = sqlx::query_as(&format!("{MESSAGE_SELECT} where m.id = $1"))
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok(j)
}

#[derive(Deserialize)]
struct MessagesQuery {
    /// Id del mensaje: los anteriores a él.
    before: Option<Uuid>,
    /// Id del mensaje: los posteriores a él.
    after: Option<Uuid>,
    limit: Option<i64>,
    q: Option<String>,
    pinned: Option<bool>,
}

async fn page(
    state: &AppState,
    user: &AuthUser,
    chan: &Chan,
    q: MessagesQuery,
) -> ApiResult<Value> {
    let limit = q.limit.unwrap_or(50).clamp(1, 100);
    let pivot = q.before.or(q.after);
    let pivot_at: Option<DateTime<Utc>> = match pivot {
        Some(id) => sqlx::query_as::<_, (DateTime<Utc>,)>(
            "select created_at from chat_messages where id = $1 and channel_id = $2",
        )
        .bind(id)
        .bind(chan.channel.id)
        .fetch_optional(&state.db)
        .await?
        .map(|r| r.0),
        None => None,
    };
    let forward = q.after.is_some();
    let like =
        q.q.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.replace('%', "")));
    let order = if forward { "asc" } else { "desc" };
    let mut rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "{MESSAGE_SELECT} where m.channel_id = $1
           and ($2::timestamptz is null or (case when $3 then m.created_at > $2 else m.created_at < $2 end))
           and ($4::text is null or (m.deleted_at is null and m.body ilike $4))
           and (not $5 or (m.pinned_at is not null and m.deleted_at is null))
           and not m.in_thread
         order by m.created_at {order} limit $6"
    ))
    .bind(chan.channel.id)
    .bind(pivot_at)
    .bind(forward)
    .bind(like)
    .bind(q.pinned.unwrap_or(false))
    .bind(limit + 1)
    .fetch_all(&state.db)
    .await?;
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    if !forward {
        rows.reverse();
    }
    let (unread, muted): (i64, bool) = sqlx::query_as(
        "select (select count(*) from chat_messages m where m.channel_id = $1 and m.created_at > me.last_read_at and m.author_id is distinct from $2 and m.deleted_at is null), me.muted
         from chat_channel_members me where me.channel_id = $1 and me.user_id = $2",
    )
    .bind(chan.channel.id)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or((0, false));
    let items: Vec<Value> = rows.into_iter().map(|r| r.0).collect();
    Ok(json!({
        "channelId": chan.channel.id, "items": items,
        "hasMore": if forward { false } else { more },
        "hasMoreAfter": if forward { more } else { false },
        "unread": unread, "muted": muted,
    }))
}

async fn messages(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Query(q): Query<MessagesQuery>,
) -> ApiResult<Json<Value>> {
    Ok(Json(page(&state, &user, &chan, q).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NewMessage {
    body: Option<String>,
    reply_to_id: Option<Uuid>,
    attachment_ids: Option<Vec<Uuid>>,
    /// Respuesta escrita desde el panel del hilo: no aparece en la conversación general.
    en_hilo: Option<bool>,
}

async fn send(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Json(b): Json<NewMessage>,
) -> ApiResult<Json<Value>> {
    if !chan.can_write {
        return Err(ApiError::forbidden("You cannot write in this chat"));
    }
    let channel_id = chan.channel.id;
    let body = b.body.unwrap_or_default().trim().to_string();
    let attachments = b.attachment_ids.unwrap_or_default();
    if (body.is_empty() && attachments.is_empty())
        || body.chars().count() > MAX_BODY
        || attachments.len() > 10
    {
        return Err(ApiError::validation(
            "A message needs text or files, up to 4000 characters and 10 files",
        ));
    }
    if let Some(r) = b.reply_to_id {
        let ok: Option<(i32,)> =
            sqlx::query_as("select 1 from chat_messages where id = $1 and channel_id = $2")
                .bind(r)
                .bind(channel_id)
                .fetch_optional(&state.db)
                .await?;
        ok.ok_or_else(|| ApiError::validation("The replied message is not in this chat"))?;
    }
    let mut tx = state.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as("insert into chat_messages (channel_id, author_id, body, reply_to, in_thread) values ($1,$2,$3,$4,$5) returning id")
        .bind(channel_id)
        .bind(user.id)
        .bind(&body)
        .bind(b.reply_to_id)
        .bind(b.en_hilo.unwrap_or(false) && b.reply_to_id.is_some())
        .fetch_one(&mut *tx)
        .await?;
    if !attachments.is_empty() {
        let res = sqlx::query("update chat_attachments set message_id = $1 where id = any($2) and uploaded_by = $3 and message_id is null")
            .bind(id)
            .bind(&attachments)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
        if res.rows_affected() as usize != attachments.len() {
            return Err(ApiError::validation(
                "Some attachment is not yours or was already sent",
            ));
        }
    }
    sqlx::query("insert into chat_channel_members (channel_id, user_id) values ($1,$2) on conflict (channel_id, user_id) do update set last_read_at = now()").bind(channel_id).bind(user.id).execute(&mut *tx).await?;
    tx.commit().await?;

    let aud = audience(&state, &chan.channel).await;
    let mensaje = message_json(&state, id).await?;
    fan_out(
        &state,
        &chan.channel,
        user.id,
        "chat.mensaje",
        json!({ "mensaje": mensaje }),
        true,
    )
    .await;
    if chan.channel.kind == "direct" {
        let (name,): (String,) = sqlx::query_as("select name from users where id = $1")
            .bind(user.id)
            .fetch_one(&state.db)
            .await?;
        for peer in aud.into_iter().filter(|u| *u != user.id) {
            push::send_to_user(
                &state,
                peer,
                "chat.message",
                &json!({ "from": name, "body": body, "channelId": channel_id }),
            );
        }
    }
    Ok(Json(mensaje))
}

fn message_id(params: &HashMap<String, String>) -> ApiResult<Uuid> {
    params
        .get("message_id")
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| ApiError::validation("Invalid message"))
}

/// Autor de un mensaje vivo de este canal.
async fn live_message(state: &AppState, channel_id: Uuid, id: Uuid) -> ApiResult<Option<Uuid>> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as("select author_id from chat_messages where id = $1 and channel_id = $2 and deleted_at is null")
        .bind(id)
        .bind(channel_id)
        .fetch_optional(&state.db)
        .await?;
    Ok(r.ok_or_else(ApiError::not_found)?.0)
}

/// Emite un evento en vivo a cada persona del canal, con la forma que lee el navegador.
/// Se emite una copia **por destinatario** porque `mio`, `peerId` y `silenciado` dependen de quién
/// la recibe. `extra` es un objeto que se mezcla con los campos comunes.
async fn fan_out(
    state: &AppState,
    ch: &Channel,
    actor: Uuid,
    tipo: &str,
    extra: Value,
    with_context: bool,
) {
    let aud = audience(state, ch).await;
    let actor_name: Option<(String,)> = sqlx::query_as("select name from users where id = $1")
        .bind(actor)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    let muted: HashMap<Uuid, bool> = sqlx::query_as::<_, (Uuid, bool)>(
        "select user_id, muted from chat_channel_members where channel_id = $1",
    )
    .bind(ch.id)
    .fetch_all(&state.db)
    .await
    .map(|r| r.into_iter().collect())
    .unwrap_or_default();
    let project: Option<(String, String)> = match ch.project_id {
        Some(pid) => sqlx::query_as("select name, slug from projects where id = $1")
            .bind(pid)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let now = Utc::now();
    for r in aud {
        let mut obj = json!({
            "tipo": tipo, "channelId": ch.id, "actorId": actor, "at": now,
            "actorName": actor_name.as_ref().map(|n| n.0.clone()), "mio": r == actor,
        });
        if with_context {
            let peer = if ch.kind == "direct" {
                muted.keys().copied().find(|u| *u != r)
            } else {
                None
            };
            obj["channelKind"] = json!(if ch.kind == "direct" {
                "DIRECT"
            } else {
                "PROJECT"
            });
            obj["projectId"] = json!(ch.project_id);
            obj["projectName"] = json!(project.as_ref().map(|p| p.0.clone()));
            obj["projectSlug"] = json!(project.as_ref().map(|p| p.1.clone()));
            obj["peerId"] = json!(peer);
            obj["silenciado"] = json!(muted.get(&r).copied().unwrap_or(false));
        }
        if let (Some(o), Some(e)) = (obj.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        state.events.emit("evento", obj, vec![r]);
    }
}

#[derive(Deserialize)]
struct EditMessage {
    body: String,
}

async fn edit(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
    Json(b): Json<EditMessage>,
) -> ApiResult<Json<Value>> {
    let id = message_id(&params)?;
    let author = live_message(&state, chan.channel.id, id).await?;
    if author != Some(user.id) || !chan.can_write {
        return Err(ApiError::forbidden("Only the author can edit a message"));
    }
    let body = b.body.trim();
    if body.is_empty() || body.chars().count() > MAX_BODY {
        return Err(ApiError::validation("A message needs 1-4000 characters"));
    }
    sqlx::query("update chat_messages set body = $2, edited_at = now() where id = $1")
        .bind(id)
        .bind(body)
        .execute(&state.db)
        .await?;
    let msg = message_json(&state, id).await?;
    fan_out(
        &state,
        &chan.channel,
        user.id,
        "chat.editado",
        json!({ "messageId": id, "body": msg["body"], "editedAt": msg["editedAt"] }),
        false,
    )
    .await;
    Ok(Json(msg))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let id = message_id(&params)?;
    let author = live_message(&state, chan.channel.id, id).await?;
    let is_admin = match chan.channel.project_id {
        Some(pid) => access::project_access(&state.db, &user, pid)
            .await?
            .is_some_and(|a| a.role >= Role::Admin),
        None => false,
    };
    if author != Some(user.id) && !is_admin {
        return Err(ApiError::forbidden(
            "Only the author or a project admin can delete a message",
        ));
    }
    sqlx::query("update chat_messages set deleted_at = now(), body = '', pinned_at = null, pinned_by = null where id = $1").bind(id).execute(&state.db).await?;
    sqlx::query("delete from chat_attachments where message_id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;
    fan_out(
        &state,
        &chan.channel,
        user.id,
        "chat.borrado",
        json!({ "messageId": id }),
        false,
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct React {
    emoji: String,
    on: bool,
}

async fn react(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
    Json(b): Json<React>,
) -> ApiResult<Json<Value>> {
    let id = message_id(&params)?;
    live_message(&state, chan.channel.id, id).await?;
    if !chan.can_write || b.emoji.chars().count() > 8 || b.emoji.is_empty() {
        return Err(ApiError::validation("Invalid reaction"));
    }
    if b.on {
        sqlx::query("insert into chat_reactions (message_id, user_id, emoji) values ($1,$2,$3) on conflict do nothing").bind(id).bind(user.id).bind(&b.emoji).execute(&state.db).await?;
    } else {
        sqlx::query(
            "delete from chat_reactions where message_id = $1 and user_id = $2 and emoji = $3",
        )
        .bind(id)
        .bind(user.id)
        .bind(&b.emoji)
        .execute(&state.db)
        .await?;
    }
    fan_out(
        &state,
        &chan.channel,
        user.id,
        "chat.reaccion",
        json!({ "messageId": id, "emoji": b.emoji, "on": b.on }),
        false,
    )
    .await;
    Ok(Json(message_json(&state, id).await?))
}

#[derive(Deserialize)]
struct Pin {
    on: bool,
}

async fn pin(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
    Json(b): Json<Pin>,
) -> ApiResult<Json<Value>> {
    let id = message_id(&params)?;
    live_message(&state, chan.channel.id, id).await?;
    if !chan.can_write {
        return Err(ApiError::forbidden("You cannot write in this chat"));
    }
    sqlx::query("update chat_messages set pinned_at = case when $2 then now() end, pinned_by = case when $2 then $3::uuid end where id = $1")
        .bind(id)
        .bind(b.on)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    fan_out(&state, &chan.channel, user.id, "chat.fijado", json!({ "messageId": id, "pinned": b.on, "pinnedById": if b.on { Some(user.id) } else { None } }), false).await;
    Ok(Json(
        json!({ "messageId": id, "pinned": b.on, "pinnedById": if b.on { Some(user.id) } else { None } }),
    ))
}

async fn thread(
    State(state): State<AppState>,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let id = message_id(&params)?;
    let root = message_json(&state, id).await?;
    if root["channelId"].as_str() != Some(&chan.channel.id.to_string()) {
        return Err(ApiError::not_found());
    }
    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "{MESSAGE_SELECT} where m.reply_to = $1 and m.deleted_at is null order by m.created_at"
    ))
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(
        json!({ "root": root, "replies": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() }),
    ))
}

// --- Lectura, silencio y recibos --------------------------------------------------------------

async fn mark_read(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
) -> ApiResult<Json<Value>> {
    sqlx::query("update chat_channel_members set last_read_at = now() where channel_id = $1 and user_id = $2").bind(chan.channel.id).bind(user.id).execute(&state.db).await?;
    fan_out(
        &state,
        &chan.channel,
        user.id,
        "chat.leido",
        json!({ "hasta": Utc::now() }),
        false,
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Mute {
    muted: bool,
}

async fn mute(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Json(b): Json<Mute>,
) -> ApiResult<Json<Value>> {
    sqlx::query(
        "update chat_channel_members set muted = $3 where channel_id = $1 and user_id = $2",
    )
    .bind(chan.channel.id)
    .bind(user.id)
    .bind(b.muted)
    .execute(&state.db)
    .await?;
    Ok(Json(json!({ "muted": b.muted })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    user_id: Uuid,
    last_read_at: DateTime<Utc>,
}

async fn receipts(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
) -> ApiResult<Json<Vec<Receipt>>> {
    Ok(Json(
        sqlx::query_as("select user_id, last_read_at from chat_channel_members where channel_id = $1 and user_id <> $2")
            .bind(chan.channel.id)
            .bind(user.id)
            .fetch_all(&state.db)
            .await?,
    ))
}

/// A quién se puede mencionar. En privados solo la otra persona; no se referencian tareas.
async fn mentionables(State(state): State<AppState>, chan: Chan) -> ApiResult<Json<Value>> {
    let people = match (&chan.peer, chan.channel.project_id) {
        (Some(peer), _) => vec![*peer],
        (None, Some(pid)) => access::project_audience(&state.db, pid).await,
        _ => vec![],
    };
    Ok(Json(json!({ "people": people, "refs": [] })))
}

// --- Adjuntos ---------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentView {
    id: Uuid,
    channel_id: Uuid,
    message_id: Option<Uuid>,
    filename: String,
    mime_type: String,
    size: i32,
    uploaded_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    mut multipart: Multipart,
) -> ApiResult<Json<AttachmentView>> {
    if !chan.can_write {
        return Err(ApiError::forbidden("You cannot write in this chat"));
    }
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
    if data.is_empty() || data.len() > MAX_FILE {
        return Err(ApiError::new(
            axum::http::StatusCode::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "Files can be up to 10 MB",
        ));
    }
    let (id, created_at): (Uuid, DateTime<Utc>) = sqlx::query_as("insert into chat_attachments (uploaded_by, filename, mime_type, size_bytes, data) values ($1,$2,$3,$4,$5) returning id, created_at")
        .bind(user.id)
        .bind(&filename)
        .bind(&mime)
        .bind(data.len() as i32)
        .bind(data.to_vec())
        .fetch_one(&state.db)
        .await?;
    Ok(Json(AttachmentView {
        id,
        channel_id: chan.channel.id,
        message_id: None,
        filename,
        mime_type: mime,
        size: data.len() as i32,
        uploaded_by: user.id,
        created_at,
    }))
}

fn attachment_id(params: &HashMap<String, String>) -> ApiResult<Uuid> {
    params
        .get("attachment_id")
        .and_then(|p| p.parse().ok())
        .ok_or_else(|| ApiError::validation("Invalid attachment"))
}

/// Solo se retira un adjunto propio que todavía no se envió.
async fn remove_attachment(
    State(state): State<AppState>,
    user: AuthUser,
    _chan: Chan,
    Path(params): Path<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let id = attachment_id(&params)?;
    let res = sqlx::query(
        "delete from chat_attachments where id = $1 and uploaded_by = $2 and message_id is null",
    )
    .bind(id)
    .bind(user.id)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!({ "ok": true })))
}

async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
    Path(params): Path<HashMap<String, String>>,
) -> ApiResult<Response> {
    let id = attachment_id(&params)?;
    let row: Option<(Option<Uuid>, Option<Uuid>, String, String, Vec<u8>)> =
        sqlx::query_as("select message_id, uploaded_by, filename, mime_type, data from chat_attachments where id = $1").bind(id).fetch_optional(&state.db).await?;
    let (message_id, uploader, filename, mime, data) = row.ok_or_else(ApiError::not_found)?;
    match message_id {
        Some(mid) => {
            let ok: Option<(i32,)> =
                sqlx::query_as("select 1 from chat_messages where id = $1 and channel_id = $2")
                    .bind(mid)
                    .bind(chan.channel.id)
                    .fetch_optional(&state.db)
                    .await?;
            ok.ok_or_else(ApiError::not_found)?;
        }
        None if uploader == Some(user.id) => {}
        None => return Err(ApiError::not_found()),
    }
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

// --- Listas de conversaciones -----------------------------------------------------------------

#[derive(Serialize)]
struct LastMessage {
    body: String,
    #[serde(rename = "authorId")]
    author_id: Option<Uuid>,
    #[serde(rename = "createdAt")]
    created_at: DateTime<Utc>,
    #[serde(rename = "deletedAt")]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct ListRow {
    channel_id: Uuid,
    other_id: Uuid,
    last_body: Option<String>,
    last_author: Option<Uuid>,
    last_at: Option<DateTime<Utc>>,
    last_deleted_at: Option<DateTime<Utc>>,
    unread: i64,
    muted: bool,
}

fn last_of(r: &ListRow) -> Option<LastMessage> {
    Some(LastMessage {
        body: r.last_body.clone().unwrap_or_default(),
        author_id: r.last_author,
        created_at: r.last_at?,
        deleted_at: r.last_deleted_at,
    })
}

const LAST_PARTS: &str = "(select m.body from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_body,
    (select m.author_id from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_author,
    (select m.created_at from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_at,
    (select m.deleted_at from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_deleted_at,
    (select count(*) from chat_messages m where m.channel_id = c.id and m.created_at > me.last_read_at and m.author_id is distinct from $1 and m.deleted_at is null) as unread,
    me.muted";

async fn list_direct(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let rows: Vec<ListRow> = sqlx::query_as(&format!(
        "select c.id as channel_id, p.user_id as other_id, {LAST_PARTS}
         from chat_channels c
         join chat_channel_members me on me.channel_id = c.id and me.user_id = $1
         join chat_channel_members p on p.channel_id = c.id and p.user_id <> $1
         where c.kind = 'direct'
           and exists (select 1 from chat_messages m where m.channel_id = c.id)
         order by last_at desc nulls last"
    ))
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| json!({ "channelId": r.channel_id, "peerId": r.other_id, "ultimo": last_of(r), "unread": r.unread, "muted": r.muted }))
        .collect();
    Ok(Json(json!(items)))
}

async fn list_projects(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let rows: Vec<(
        ListRow,
        String,
        String,
        Option<String>,
        Option<String>,
        Uuid,
        Uuid,
        Option<String>,
    )> = {
        let raw: Vec<sqlx::postgres::PgRow> = sqlx::query(&format!(
            "select c.id as channel_id, p.id as other_id, {LAST_PARTS},
                    p.name as p_name, p.slug as p_slug, p.icon_key as p_icon, p.color as p_color, (select '/api/projects/' || p.id || '/image?v=' || extract(epoch from i.updated_at)::bigint from entity_images i where i.kind = 'project' and i.entity_id = p.id) as p_image, p.organization_id as p_org
             from projects p
             join organization_members sm on sm.organization_id = p.organization_id and sm.user_id = $1
             left join project_members pm on pm.project_id = p.id and pm.user_id = $1
             left join chat_channels c on c.kind = 'project' and c.project_id = p.id
             left join chat_channel_members me on me.channel_id = c.id and me.user_id = $1
             where not p.archived and (pm.user_id is not null or sm.role in ('owner','admin') or sm.sees_all_projects)
             order by p.name"
        ))
        .bind(user.id)
        .fetch_all(&state.db)
        .await?;
        use sqlx::Row;
        raw.iter()
            .map(|r| {
                (
                    ListRow {
                        channel_id: r.try_get("channel_id").unwrap_or_default(),
                        other_id: r.get("other_id"),
                        last_body: r.try_get("last_body").ok().flatten(),
                        last_author: r.try_get("last_author").ok().flatten(),
                        last_at: r.try_get("last_at").ok().flatten(),
                        last_deleted_at: r.try_get("last_deleted_at").ok().flatten(),
                        unread: r.try_get("unread").unwrap_or(0),
                        muted: r.try_get("muted").unwrap_or(false),
                    },
                    r.get("p_name"),
                    r.get("p_slug"),
                    r.try_get("p_icon").ok().flatten(),
                    r.try_get("p_color").ok().flatten(),
                    r.get("p_org"),
                    r.try_get("channel_id").unwrap_or_default(),
                    r.try_get("p_image").ok().flatten(),
                )
            })
            .collect()
    };
    let items: Vec<Value> = rows
        .iter()
        .map(|(r, name, slug, icon, color, org, channel, image)| {
            json!({
                "channelId": if r.channel_id.is_nil() { None } else { Some(channel) },
                "project": { "id": r.other_id, "name": name, "slug": slug, "iconKey": icon, "imageUrl": image, "color": color, "organizationId": org },
                "ultimo": last_of(r), "unread": r.unread, "muted": r.muted,
            })
        })
        .collect();
    Ok(Json(json!(items)))
}

/// Personas con las que se puede abrir un privado: quien comparte una organización, con los
/// proyectos que tenéis en común para dar contexto.
async fn contacts(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let people: Vec<(Uuid,)> = sqlx::query_as(
        "select distinct y.user_id from organization_members x join organization_members y on y.organization_id = x.organization_id
         where x.user_id = $1 and y.user_id <> $1",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    let shared: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "select pm2.user_id, p.id, p.name, p.slug, pm2.role from project_members pm1
         join project_members pm2 on pm2.project_id = pm1.project_id and pm2.user_id <> $1
         join projects p on p.id = pm1.project_id and not p.archived
         where pm1.user_id = $1 order by p.name",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    let items: Vec<Value> = people
        .into_iter()
        .map(|(id,)| {
            let proyectos: Vec<Value> = shared
                .iter()
                .filter(|s| s.0 == id)
                .map(|s| json!({ "id": s.1, "name": s.2, "slug": s.3, "rol": s.4 }))
                .collect();
            json!({ "userId": id, "proyectos": proyectos })
        })
        .collect();
    Ok(Json(json!(items)))
}

/// «Borrar» una conversación privada solo la saca de mi lista: la otra persona la conserva.
async fn hide_direct(
    State(state): State<AppState>,
    user: AuthUser,
    chan: Chan,
) -> ApiResult<Json<Value>> {
    if chan.channel.kind != "direct" {
        return Err(ApiError::not_found());
    }
    sqlx::query("delete from chat_channel_members where channel_id = $1 and user_id = $2")
        .bind(chan.channel.id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct DirectSummary {
    channel_id: Uuid,
    peer_id: Uuid,
    peer_name: String,
    peer_avatar_url: Option<String>,
    last_body: Option<String>,
    last_at: Option<DateTime<Utc>>,
    unread: i64,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct ProjectChatSummary {
    channel_id: Uuid,
    project_id: Uuid,
    project_name: String,
    organization_id: Uuid,
    unread: i64,
}

/// Los contadores que pinta la barra: sin leer en privados y en proyectos.
async fn summary(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let direct: Vec<DirectSummary> = sqlx::query_as(
        "select c.id as channel_id, u.id as peer_id, u.name as peer_name, u.avatar_url as peer_avatar_url,
            (select case when m.deleted_at is null then m.body end from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_body,
            (select m.created_at from chat_messages m where m.channel_id = c.id order by m.created_at desc limit 1) as last_at,
            (select count(*) from chat_messages m where m.channel_id = c.id and m.created_at > me.last_read_at and m.author_id is distinct from $1 and m.deleted_at is null) as unread
         from chat_channels c
         join chat_channel_members me on me.channel_id = c.id and me.user_id = $1 and not me.muted
         join chat_channel_members p on p.channel_id = c.id and p.user_id <> $1
         join users u on u.id = p.user_id
         where c.kind = 'direct'
         order by last_at desc nulls last",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    let projects: Vec<ProjectChatSummary> = sqlx::query_as(
        "select c.id as channel_id, p.id as project_id, p.name as project_name, p.organization_id,
            (select count(*) from chat_messages m where m.channel_id = c.id and m.created_at > me.last_read_at and m.author_id is distinct from $1 and m.deleted_at is null) as unread
         from chat_channels c
         join chat_channel_members me on me.channel_id = c.id and me.user_id = $1 and not me.muted
         join projects p on p.id = c.project_id and not p.archived
         join organization_members sm on sm.organization_id = p.organization_id and sm.user_id = $1
         left join project_members pm on pm.project_id = p.id and pm.user_id = $1
         where c.kind = 'project' and (pm.user_id is not null or sm.role in ('owner','admin') or sm.sees_all_projects)
         order by p.name",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    let total: i64 = direct.iter().map(|d| d.unread).sum::<i64>()
        + projects.iter().map(|p| p.unread).sum::<i64>();
    Ok(Json(
        json!({ "direct": direct, "projects": projects, "unread": total }),
    ))
}

/// Las rutas de un canal, que se montan bajo `/projects/{project_id}/chat` y bajo `/me/chats/{peer_id}`.
fn channel_routes() -> Router<AppState> {
    Router::new()
        .route("/messages", get(messages).post(send))
        .route(
            "/messages/{message_id}",
            axum::routing::patch(edit).delete(remove),
        )
        .route("/messages/{message_id}/react", post(react))
        .route("/messages/{message_id}/pin", post(pin))
        .route("/messages/{message_id}/thread", get(thread))
        .route("/read", post(mark_read))
        .route("/mute", post(mute))
        .route("/receipts", get(receipts))
        .route("/mentionables", get(mentionables))
        .route("/attachments", post(upload))
        .route("/attachments/{attachment_id}", delete(remove_attachment))
        .route("/attachments/{attachment_id}/content", get(download))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me/chat-summary", get(summary))
        .route("/me/chats", get(list_direct))
        .route("/me/chats/projects", get(list_projects))
        .route("/me/chats/contacts", get(contacts))
        .route("/me/chats/{peer_id}", delete(hide_direct))
        .nest("/me/chats/{peer_id}", channel_routes())
        .nest("/projects/{project_id}/chat", channel_routes())
}
