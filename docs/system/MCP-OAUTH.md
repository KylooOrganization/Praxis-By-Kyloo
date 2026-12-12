# MCP con OAuth (Kyloo Accounts)

Praxis es el **servidor de recursos**; Kyloo Accounts es el de autorización. Praxis nunca emite
tokens de OAuth: solo verifica los de Kyloo con el SDK `kyloo-auth` (Rust, en el repositorio
`Kyloo-OAuth`, `packages/auth-rs`, publicado en crates.io). El crate `praxis-oidc` es otra cosa: el login de la web.

## Flujo

1. El cliente de IA pide `POST /api/mcp` sin token → 401 con
   `WWW-Authenticate: Bearer resource_metadata=".../.well-known/oauth-protected-resource"`.
2. Esa ruta (`GET /api/well-known/oauth-protected-resource`, reescrita en `next.config.ts`)
   anuncia `resource` y el servidor de autorización.
3. El cliente se registra y autoriza en Kyloo. Antes del consentimiento, Kyloo manda a la persona
   a `/main/connect?token=<JWT>`: elige **organización** y **permisos** (leer siempre; editar y
   borrar opcionales, borrar apagado).
4. `POST /api/mcp/connect/complete` guarda la conexión (`mcp_connections`), cierra el paso en Kyloo
   (`complete_connection`) y devuelve `returnUrl`. Si Kyloo no lo cierra, la fila se borra.
5. Cada token de acceso trae `connection_id`: el extractor `AuthUser` lo resuelve a usuario,
   organización y permisos. **Los roles de proyecto se siguen comprobando en cada llamada**: el
   token no concede nada por sí mismo.

## Invariantes

- El enlace de conexión solo vale para la cuenta de Kyloo a la que se envió (`ACCOUNT_MISMATCH`).
- Sin `connection_id` o con una conexión revocada → 401. Una caída de Kyloo → 503, no 401.
- La organización puede apagar el MCP (`mcp_enabled`); también bloquea nuevas conexiones.
- Los eventos (`POST /api/kyloo/events`) se deduplican por `jti` y se aplican en una transacción:
  `credentials_changed` cierra sesiones, tokens y conexiones; `suspended` además suspende;
  `deleted` borra la cuenta; `updated` cambia el correo por `sub`.

## Puesta en marcha

- Env: `KYLOO_ISSUER`, `KYLOO_CLIENT_ID`, `KYLOO_CLIENT_SECRET`, `MCP_RESOURCE` (opcional).
- En Kyloo: cliente `praxis` con `connectUrl` = `<PUBLIC_URL>/main/connect` y `webhookUrl` =
  `<PUBLIC_URL>/api/kyloo/events`; el dominio público del `resource` se gestiona en Hostinger.
- Pruebas: `cargo test -p praxis-api` (usa `TestIssuer` del SDK y una base temporal por prueba).
