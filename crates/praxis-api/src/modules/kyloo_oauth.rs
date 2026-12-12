//! OAuth del MCP con Kyloo Accounts: Praxis es el **servidor de recursos**, Kyloo el de autorización.
//!
//! Tres piezas:
//! - **Metadatos del recurso** (RFC 9728): dicen a ChatGPT o Claude que se entra con una cuenta Kyloo.
//! - **Paso de conexión**: entre el login y el consentimiento, la persona elige con qué organización
//!   trabajará ese cliente de IA y qué podrá hacer. Lo que se guarda vuelve en el token como `connection_id`.
//! - **Eventos**: Kyloo avisa de cambios de cuenta (contraseña, suspensión, borrado, correo).
//!
//! Los permisos nunca viajan en el token: el token dice quién es y qué conexión usa, y el rol de esa
//! persona en la organización y el proyecto se sigue decidiendo aquí, petición a petición.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use kyloo_auth::KylooError;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::{ApiError, ApiResult},
    state::AppState,
};

fn kyloo(state: &AppState) -> ApiResult<&kyloo_auth::Kyloo> {
    state.kyloo.as_ref().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "KYLOO_NOT_CONFIGURED",
            "Kyloo Accounts is not configured",
        )
    })
}

/// Un token de conexión malo o caducado es culpa de quien llega con él; una caída de Kyloo, no.
fn from_sdk(error: KylooError) -> ApiError {
    match error {
        KylooError::InvalidToken(_) => ApiError::new(
            StatusCode::BAD_REQUEST,
            "INVALID_CONNECT_TOKEN",
            "The connection link is invalid or expired",
        ),
        KylooError::Unavailable(_) => ApiError::new(
            StatusCode::BAD_GATEWAY,
            "KYLOO_UNAVAILABLE",
            "Kyloo Accounts is not reachable",
        ),
        KylooError::Rejected(_) => ApiError::new(
            StatusCode::BAD_GATEWAY,
            "KYLOO_REJECTED",
            "Kyloo Accounts rejected the request",
        ),
        KylooError::Misconfigured(message) => ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "KYLOO_NOT_CONFIGURED",
            message,
        ),
    }
}

fn session_only(user: &AuthUser) -> ApiResult<()> {
    if user.scope_organization.is_some() {
        return Err(ApiError::forbidden("Tokens cannot manage connections"));
    }
    Ok(())
}

// --- Metadatos del recurso protegido (RFC 9728) -------------------------------------------------

async fn resource_metadata(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let issuer = state
        .config
        .providers
        .iter()
        .find(|p| p.name == "kyloo")
        .map(|p| p.issuer.trim_end_matches('/').to_string())
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "NOT_FOUND", "Not found"))?;
    Ok(Json(json!({
        "resource": state.config.mcp_resource,
        "authorization_servers": [issuer],
        "bearer_methods_supported": ["header"],
        "scopes_supported": ["praxis:read", "praxis:write"],
        "resource_name": "Praxis",
    })))
}

// --- Paso de conexión ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PreviewQuery {
    token: String,
}

/// Comprueba que quien está en sesión es la misma persona a la que Kyloo mandó aquí. Sin esto, un
/// enlace de conexión reenviado a otra cuenta de Praxis la conectaría a la IA de un tercero.
async fn same_person(state: &AppState, user: &AuthUser, sub: &str) -> ApiResult<()> {
    let linked: Option<(Uuid,)> =
        sqlx::query_as("select user_id from identities where provider = 'kyloo' and subject = $1")
            .bind(sub)
            .fetch_optional(&state.db)
            .await?;
    match linked {
        Some((id,)) if id == user.id => Ok(()),
        _ => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "ACCOUNT_MISMATCH",
            "This link belongs to another Kyloo account",
        )),
    }
}

async fn connect_preview(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<PreviewQuery>,
) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    let claims = kyloo(&state)?
        .verify_connect_token(&q.token)
        .await
        .map_err(from_sdk)?;
    same_person(&state, &user, &claims.sub).await?;
    let organizations: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "select o.id, o.name, m.role, o.mcp_enabled from organization_members m join organizations o on o.id = m.organization_id
         where m.user_id = $1 order by o.personal desc, o.name",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({
        "clientId": claims.client_id,
        "clientName": claims.client_name,
        "email": claims.email,
        "organizations": organizations
            .into_iter()
            .map(|(id, name, role, mcp_enabled)| json!({ "id": id, "name": name, "role": role, "mcpEnabled": mcp_enabled }))
            .collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CompleteConnect {
    token: String,
    organization_id: Uuid,
    #[serde(default)]
    scopes: Vec<String>,
}

async fn connect_complete(
    State(state): State<AppState>,
    user: AuthUser,
    Json(b): Json<CompleteConnect>,
) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    let sdk = kyloo(&state)?;
    let claims = sdk.verify_connect_token(&b.token).await.map_err(from_sdk)?;
    same_person(&state, &user, &claims.sub).await?;
    let member: Option<(bool,)> = sqlx::query_as(
        "select o.mcp_enabled from organization_members m join organizations o on o.id = m.organization_id
         where m.organization_id = $1 and m.user_id = $2",
    )
    .bind(b.organization_id)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?;
    match member {
        None => {
            return Err(ApiError::forbidden(
                "You are not a member of that organization",
            ))
        }
        Some((false,)) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "MCP_DISABLED",
                "This organization has turned off MCP access",
            ))
        }
        Some((true,)) => {}
    }
    // Leer siempre; escribir y borrar solo si la persona lo marcó. Nada más.
    let mut scopes = vec!["read".to_string()];
    for scope in &b.scopes {
        if matches!(scope.as_str(), "write" | "delete") && !scopes.contains(scope) {
            scopes.push(scope.clone());
        }
    }
    let reference = praxis_oidc::random_token(32);
    sqlx::query("insert into mcp_connections (reference_id, user_id, organization_id, client_id, client_name, scopes) values ($1,$2,$3,$4,$5,$6)")
        .bind(&reference)
        .bind(user.id)
        .bind(b.organization_id)
        .bind(&claims.client_id)
        .bind(&claims.client_name)
        .bind(&scopes)
        .execute(&state.db)
        .await?;
    // Si Kyloo no cierra el paso, la conexión no debe quedar viva: nadie tiene un token para ella.
    if let Err(error) = sdk
        .complete_connection(&claims.connect_id, &reference)
        .await
    {
        let _ = sqlx::query("delete from mcp_connections where reference_id = $1")
            .bind(&reference)
            .execute(&state.db)
            .await;
        return Err(from_sdk(error));
    }
    Ok(Json(json!({ "returnUrl": claims.return_url })))
}

// --- Conexiones de la persona -------------------------------------------------------------------

async fn list_connections(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(Uuid, String, String, Uuid, String, Vec<String>, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "select c.id, c.client_name, c.client_id, c.organization_id, o.name, c.scopes, c.created_at, c.last_used_at
         from mcp_connections c join organizations o on o.id = c.organization_id
         where c.user_id = $1 and c.revoked_at is null order by c.created_at desc",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .map(|(id, client_name, client_id, organization_id, organization_name, scopes, created_at, last_used_at)| {
                json!({ "id": id, "clientName": client_name, "clientId": client_id, "organizationId": organization_id,
                        "organizationName": organization_name, "scopes": scopes, "createdAt": created_at, "lastUsedAt": last_used_at })
            })
            .collect(),
    )))
}

async fn revoke_connection(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    session_only(&user)?;
    let res = sqlx::query("update mcp_connections set revoked_at = now() where id = $1 and user_id = $2 and revoked_at is null")
        .bind(id)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!({ "ok": true })))
}

// --- Eventos de Kyloo ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct EventBody {
    token: String,
}

/// `POST /kyloo/events`. El token firmado **es** la autenticación. Responde 200 solo cuando el evento
/// quedó procesado: si no, Kyloo reintenta, y por eso registrar el `jti` y actuar van en una transacción.
async fn receive_event(
    State(state): State<AppState>,
    Json(b): Json<EventBody>,
) -> ApiResult<Json<Value>> {
    let claims = kyloo(&state)?
        .verify_event_token(&b.token)
        .await
        .map_err(|e| match e {
            KylooError::InvalidToken(_) => ApiError::new(
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "Invalid event token",
            ),
            other => from_sdk(other),
        })?;
    let mut tx = state.db.begin().await?;
    let fresh =
        sqlx::query("insert into kyloo_events (jti, event) values ($1, $2) on conflict do nothing")
            .bind(&claims.id)
            .bind(&claims.event)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
    if !fresh {
        return Ok(Json(json!({ "ok": true, "duplicate": true })));
    }
    let linked: Option<(Uuid,)> =
        sqlx::query_as("select user_id from identities where provider = 'kyloo' and subject = $1")
            .bind(&claims.sub)
            .fetch_optional(&mut *tx)
            .await?;
    // Una persona que nunca entró a Praxis no tiene nada que cerrar ni borrar.
    if let Some((user_id,)) = linked {
        match claims.event.as_str() {
            "user.credentials_changed" => close_access(&mut tx, user_id, false).await?,
            "user.suspended" => close_access(&mut tx, user_id, true).await?,
            "user.deleted" => super::users::delete_account(&mut tx, user_id).await?,
            "user.updated" => {
                // Por `sub`, no por el correo viejo. Si el nuevo ya es de otra cuenta de Praxis, no se lo quitamos a nadie.
                let taken: Option<(Uuid,)> =
                    sqlx::query_as("select id from users where lower(email) = $1 and id <> $2")
                        .bind(&claims.email)
                        .bind(user_id)
                        .fetch_optional(&mut *tx)
                        .await?;
                if taken.is_none() {
                    sqlx::query("update users set email = $2 where id = $1")
                        .bind(user_id)
                        .bind(&claims.email)
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("update identities set email = $2 where user_id = $1 and provider = 'kyloo'").bind(user_id).bind(&claims.email).execute(&mut *tx).await?;
                }
            }
            // Un evento que este Praxis no conoce se registra y se ignora: Kyloo puede añadir otros.
            other => tracing::info!(event = other, "evento de Kyloo sin acción"),
        }
    }
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

/// Cierra sesiones, tokens personales y conexiones de IA. Con `suspend`, además bloquea la cuenta.
async fn close_access(
    tx: &mut sqlx::PgConnection,
    user_id: Uuid,
    suspend: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query("delete from sessions where user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "update personal_tokens set revoked_at = now() where user_id = $1 and revoked_at is null",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "update mcp_connections set revoked_at = now() where user_id = $1 and revoked_at is null",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    if suspend {
        sqlx::query("update users set suspended = true where id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/well-known/oauth-protected-resource",
            get(resource_metadata),
        )
        .route("/mcp/connect/preview", get(connect_preview))
        .route("/mcp/connect/complete", post(connect_complete))
        .route("/me/mcp-connections", get(list_connections))
        .route("/me/mcp-connections/{id}", delete(revoke_connection))
        .route("/kyloo/events", post(receive_event))
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc, time::Duration};

    use axum::{
        body::Body,
        http::{header, Method, Request, StatusCode},
        Router,
    };
    use http_body_util::BodyExt;
    use kyloo_auth::{testing::TestIssuer, Kyloo, KylooOptions};
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        config::Config,
        events::Events,
        routes,
        state::{AppState, Inner},
        util::sha256,
    };

    const CLIENT: &str = "praxis";

    struct World {
        app: Router,
        issuer: TestIssuer,
        db: PgPool,
        resource: String,
    }

    /// Un «Kyloo» que responde 200 a todo (el cierre del paso de conexión).
    async fn fake_accounts(status: u16) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let _ = socket.read(&mut buf).await;
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        base
    }

    async fn world(db: PgPool, accounts_status: u16) -> World {
        let accounts = fake_accounts(accounts_status).await;
        let issuer_url = format!("{accounts}/api/auth");
        let resource = "http://localhost:4100/api/mcp".to_string();
        let issuer = TestIssuer::new(&issuer_url, CLIENT, Some(&resource));
        let mut options = KylooOptions::new(&issuer_url, CLIENT);
        options.client_secret = Some("secreto".into());
        options.resource = Some(resource.clone());
        options.keys = Some(issuer.keys());
        options.timeout = Some(Duration::from_secs(2));
        let config = Config {
            development: true,
            database_url: String::new(),
            bind_addr: String::new(),
            public_url: "http://localhost:4100".into(),
            admin_emails: vec![],
            providers: vec![praxis_oidc::Provider {
                name: "kyloo".into(),
                issuer: issuer_url,
                client_id: CLIENT.into(),
                client_secret: Some("secreto".into()),
                scopes: vec![],
            }],
            mcp_resource: resource.clone(),
            resend_api_key: None,
            email_from: "test".into(),
        };
        let state = AppState(Arc::new(Inner {
            db: db.clone(),
            config,
            events: Events::new(),
            oidc: HashMap::new(),
            kyloo: Some(Kyloo::new(options).unwrap()),
            http: reqwest::Client::new(),
            presence: Default::default(),
            router: Default::default(),
        }));
        let app = routes::build(state.clone());
        let _ = state.router.set(app.clone());
        World {
            app,
            issuer,
            db,
            resource,
        }
    }

    /// Una persona con identidad de Kyloo, una organización suya y una sesión de navegador.
    async fn person(db: &PgPool, sub: &str, email: &str) -> (Uuid, Uuid, String) {
        let (user,): (Uuid,) =
            sqlx::query_as("insert into users (email, name) values ($1, $1) returning id")
                .bind(email)
                .fetch_one(db)
                .await
                .unwrap();
        sqlx::query("insert into identities (user_id, provider, subject, email, email_verified) values ($1,'kyloo',$2,$3,true)")
            .bind(user).bind(sub).bind(email).execute(db).await.unwrap();
        let (org,): (Uuid,) = sqlx::query_as("insert into organizations (name, slug, personal, created_by) values ('Casa', $1, true, $2) returning id")
            .bind(format!("casa-{user}")).bind(user).fetch_one(db).await.unwrap();
        sqlx::query("insert into organization_members (organization_id, user_id, role) values ($1,$2,'owner')").bind(org).bind(user).execute(db).await.unwrap();
        let cookie = format!("sesion-{user}");
        sqlx::query("insert into sessions (user_id, token_hash, expires_at) values ($1,$2, now() + interval '1 day')")
            .bind(user).bind(sha256(&cookie)).execute(db).await.unwrap();
        (user, org, cookie)
    }

    async fn send(
        app: &Router,
        method: Method,
        uri: &str,
        headers: &[(&str, String)],
        body: Option<Value>,
    ) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let body = match body {
            Some(b) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            headers,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn cookie(c: &str) -> (&'static str, String) {
        ("cookie", format!("praxis_session={c}"))
    }
    fn bearer(t: &str) -> (&'static str, String) {
        ("authorization", format!("Bearer {t}"))
    }

    /// Conecta a `sub` con su organización personal y devuelve el `connection_id`.
    async fn connect(w: &World, sub: &str, cookie_value: &str, org: Uuid) -> String {
        let token = w.issuer.connect_token(json!({ "sub": sub }));
        let (status, _, body) = send(
            &w.app,
            Method::POST,
            "/api/mcp/connect/complete",
            &[cookie(cookie_value)],
            Some(json!({ "token": token, "organizationId": org, "scopes": ["write"] })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (reference,): (String,) = sqlx::query_as(
            "select reference_id from mcp_connections order by created_at desc limit 1",
        )
        .fetch_one(&w.db)
        .await
        .unwrap();
        reference
    }

    async fn mcp_list(w: &World, token: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
        send(
            &w.app,
            Method::POST,
            "/api/mcp",
            &[bearer(token)],
            Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })),
        )
        .await
    }

    #[sqlx::test]
    async fn sin_token_el_mcp_dice_donde_empieza_el_oauth(db: PgPool) {
        let w = world(db, 200).await;
        let (status, headers, _) =
            send(&w.app, Method::POST, "/api/mcp", &[], Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let challenge = headers
            .get(header::WWW_AUTHENTICATE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(
            challenge.contains(
                r#"resource_metadata="http://localhost:4100/.well-known/oauth-protected-resource""#
            ),
            "{challenge}"
        );
        let (status, _, meta) = send(
            &w.app,
            Method::GET,
            "/api/well-known/oauth-protected-resource",
            &[],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(meta["resource"], json!(w.resource));
        assert_eq!(meta["authorization_servers"].as_array().unwrap().len(), 1);
    }

    #[sqlx::test]
    async fn conecta_y_el_token_de_kyloo_abre_el_mcp_solo_en_esa_organizacion(db: PgPool) {
        let w = world(db, 200).await;
        let (_, org, cookie_value) = person(&w.db, "sub-ana", "ana@acme.test").await;

        let token = w.issuer.connect_token(json!({ "sub": "sub-ana" }));
        let (status, _, preview) = send(
            &w.app,
            Method::GET,
            &format!("/api/mcp/connect/preview?token={token}"),
            &[cookie(&cookie_value)],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        assert_eq!(preview["clientName"], "ChatGPT");
        assert_eq!(preview["organizations"][0]["id"], json!(org));

        let reference = connect(&w, "sub-ana", &cookie_value, org).await;
        let access = w
            .issuer
            .access_token(json!({ "sub": "sub-ana", "connection_id": reference }));
        let (status, _, body) = mcp_list(&w, &access).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body["result"]["tools"].as_array().unwrap().len() > 10);

        // Con una conexión que no existe, o de otra persona, no entra.
        let wrong = w
            .issuer
            .access_token(json!({ "sub": "sub-ana", "connection_id": "inventada" }));
        assert_eq!(mcp_list(&w, &wrong).await.0, StatusCode::UNAUTHORIZED);
        let other = w
            .issuer
            .access_token(json!({ "sub": "sub-otra", "connection_id": reference }));
        assert_eq!(mcp_list(&w, &other).await.0, StatusCode::UNAUTHORIZED);
        // Sin connection_id tampoco: el token por sí solo no dice con qué organización trabaja.
        let bare = w
            .issuer
            .access_token(json!({ "sub": "sub-ana", "connection_id": null }));
        assert_eq!(mcp_list(&w, &bare).await.0, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn un_enlace_de_conexion_de_otra_cuenta_se_rechaza(db: PgPool) {
        let w = world(db, 200).await;
        let (_, org, _) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let (_, _, bob_cookie) = person(&w.db, "sub-bob", "bob@acme.test").await;
        let token = w.issuer.connect_token(json!({ "sub": "sub-ana" }));
        let (status, _, body) = send(
            &w.app,
            Method::POST,
            "/api/mcp/connect/complete",
            &[cookie(&bob_cookie)],
            Some(json!({ "token": token, "organizationId": org })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "ACCOUNT_MISMATCH");
        let (n,): (i64,) = sqlx::query_as("select count(*) from mcp_connections")
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[sqlx::test]
    async fn no_se_conecta_a_una_organizacion_ajena_ni_con_mcp_apagado(db: PgPool) {
        let w = world(db, 200).await;
        let (_, org, ana) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let (_, other_org, _) = person(&w.db, "sub-bob", "bob@acme.test").await;
        let token = w.issuer.connect_token(json!({ "sub": "sub-ana" }));
        let (status, _, _) = send(
            &w.app,
            Method::POST,
            "/api/mcp/connect/complete",
            &[cookie(&ana)],
            Some(json!({ "token": token, "organizationId": other_org })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        sqlx::query("update organizations set mcp_enabled = false where id = $1")
            .bind(org)
            .execute(&w.db)
            .await
            .unwrap();
        let (status, _, body) = send(
            &w.app,
            Method::POST,
            "/api/mcp/connect/complete",
            &[cookie(&ana)],
            Some(json!({ "token": token, "organizationId": org })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "MCP_DISABLED");
    }

    #[sqlx::test]
    async fn si_kyloo_no_cierra_el_paso_no_queda_conexion_viva(db: PgPool) {
        let w = world(db, 409).await;
        let (_, org, ana) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let token = w.issuer.connect_token(json!({ "sub": "sub-ana" }));
        let (status, _, body) = send(
            &w.app,
            Method::POST,
            "/api/mcp/connect/complete",
            &[cookie(&ana)],
            Some(json!({ "token": token, "organizationId": org })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
        let (n,): (i64,) = sqlx::query_as("select count(*) from mcp_connections")
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[sqlx::test]
    async fn revocar_la_conexion_corta_el_acceso_y_solo_se_revoca_la_propia(db: PgPool) {
        let w = world(db, 200).await;
        let (_, org, ana) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let (_, _, bob) = person(&w.db, "sub-bob", "bob@acme.test").await;
        let reference = connect(&w, "sub-ana", &ana, org).await;
        let access = w
            .issuer
            .access_token(json!({ "sub": "sub-ana", "connection_id": reference }));
        let (_, _, list) = send(
            &w.app,
            Method::GET,
            "/api/me/mcp-connections",
            &[cookie(&ana)],
            None,
        )
        .await;
        let id = list[0]["id"].as_str().unwrap().to_string();
        let (status, _, _) = send(
            &w.app,
            Method::DELETE,
            &format!("/api/me/mcp-connections/{id}"),
            &[cookie(&bob)],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(mcp_list(&w, &access).await.0, StatusCode::OK);
        let (status, _, _) = send(
            &w.app,
            Method::DELETE,
            &format!("/api/me/mcp-connections/{id}"),
            &[cookie(&ana)],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(mcp_list(&w, &access).await.0, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test]
    async fn eventos_cambio_de_contrasena_cierra_sesiones_y_conexiones_y_es_idempotente(
        db: PgPool,
    ) {
        let w = world(db, 200).await;
        let (user, org, ana) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let reference = connect(&w, "sub-ana", &ana, org).await;
        let access = w
            .issuer
            .access_token(json!({ "sub": "sub-ana", "connection_id": reference }));
        let event = w.issuer.event_token(
            "user.credentials_changed",
            json!({ "sub": "sub-ana", "jti": "evt-1" }),
        );
        let (status, _, _) = send(
            &w.app,
            Method::POST,
            "/api/kyloo/events",
            &[],
            Some(json!({ "token": event })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(mcp_list(&w, &access).await.0, StatusCode::UNAUTHORIZED);
        let (sessions,): (i64,) =
            sqlx::query_as("select count(*) from sessions where user_id = $1")
                .bind(user)
                .fetch_one(&w.db)
                .await
                .unwrap();
        assert_eq!(sessions, 0);
        // Repetido: se contesta bien y no se vuelve a procesar.
        let (status, _, body) = send(
            &w.app,
            Method::POST,
            "/api/kyloo/events",
            &[],
            Some(json!({ "token": event })),
        )
        .await;
        assert_eq!(
            (status, body["duplicate"].clone()),
            (StatusCode::OK, json!(true))
        );
        // La cuenta sigue viva: una contraseña nueva no suspende a nadie.
        let (suspended,): (bool,) = sqlx::query_as("select suspended from users where id = $1")
            .bind(user)
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert!(!suspended);
    }

    #[sqlx::test]
    async fn eventos_suspendida_borrada_y_correo_nuevo(db: PgPool) {
        let w = world(db, 200).await;
        let (ana, _, _) = person(&w.db, "sub-ana", "ana@acme.test").await;
        let (bob, _, _) = person(&w.db, "sub-bob", "bob@acme.test").await;
        let (carol, _, _) = person(&w.db, "sub-carol", "carol@acme.test").await;

        let post = |event: &str, sub: &str, jti: &str, email: &str| {
            let token = w
                .issuer
                .event_token(event, json!({ "sub": sub, "jti": jti, "email": email }));
            send(
                &w.app,
                Method::POST,
                "/api/kyloo/events",
                &[],
                Some(json!({ "token": token })),
            )
        };
        assert_eq!(
            post("user.suspended", "sub-ana", "e1", "ana@acme.test")
                .await
                .0,
            StatusCode::OK
        );
        let (s,): (bool,) = sqlx::query_as("select suspended from users where id = $1")
            .bind(ana)
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert!(s);

        assert_eq!(
            post("user.deleted", "sub-bob", "e2", "bob@acme.test")
                .await
                .0,
            StatusCode::OK
        );
        let (n,): (i64,) = sqlx::query_as("select count(*) from users where id = $1")
            .bind(bob)
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert_eq!(n, 0);

        // El correo nuevo se aplica por `sub`; si ya es de otra cuenta, no se le quita a nadie.
        assert_eq!(
            post("user.updated", "sub-carol", "e3", "carol.nueva@acme.test")
                .await
                .0,
            StatusCode::OK
        );
        let (email,): (String,) = sqlx::query_as("select email from users where id = $1")
            .bind(carol)
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert_eq!(email, "carol.nueva@acme.test");
        assert_eq!(
            post("user.updated", "sub-carol", "e4", "ana@acme.test")
                .await
                .0,
            StatusCode::OK
        );
        let (email,): (String,) = sqlx::query_as("select email from users where id = $1")
            .bind(carol)
            .fetch_one(&w.db)
            .await
            .unwrap();
        assert_eq!(email, "carol.nueva@acme.test");

        // Una persona que nunca entró a Praxis: se acepta sin hacer nada.
        assert_eq!(
            post("user.deleted", "sub-desconocida", "e5", "x@acme.test")
                .await
                .0,
            StatusCode::OK
        );
    }

    #[sqlx::test]
    async fn un_evento_con_firma_ajena_se_rechaza(db: PgPool) {
        let w = world(db, 200).await;
        let impostor = TestIssuer::new(w.issuer.issuer(), CLIENT, None);
        let token = impostor.event_token("user.deleted", json!({}));
        let (status, _, _) = send(
            &w.app,
            Method::POST,
            "/api/kyloo/events",
            &[],
            Some(json!({ "token": token })),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
