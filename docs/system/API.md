# API

- Todo bajo `/api`. JSON en camelCase, sin sobre de respuesta.
- Errores: `{ "error": { "code", "message" } }`. El `code` es estable y el cliente lo traduce (`error.<CODE>`).
- Sesión: cookie `praxis_session`. Token personal: `Authorization: Bearer prx_…` (válido para una sola organización).
- Entrada de desarrollo: `POST /api/auth/dev-login` (solo si `APP_ENV` no es `production`).
- Proveedores: `GET /api/auth/providers`; inicio: `/api/auth/{provider}/start`.

## Códigos de error

`ACCESS_DENIED` `ACCOUNT_SUSPENDED` `ALREADY_EXISTS` `ALREADY_MEMBER` `BAD_REQUEST` `BOARD_NAME_TAKEN`
`FIELD_NAME_TAKEN` `FILE_TOO_LARGE` `FORBIDDEN` `INTERNAL` `INVITATION_EMAIL_MISMATCH` `INVITATION_INVALID`
`LABEL_NAME_TAKEN` `LAST_BOARD` `LAST_COLUMN` `LOGIN_EXPIRED` `MCP_DISABLED` `NOT_FOUND` `NOT_IN_ORG`
`OWNER_CANNOT_LEAVE` `PROJECT_ARCHIVED` `PROVIDER_ERROR` `SCRUM_DISABLED` `SOLE_OWNER` `SPRINT_ACTIVE`
`SPRINT_CLOSED` `SPRINT_NOT_ACTIVE` `SPRINT_NOT_PLANNED` `TOO_MANY_TOKENS` `UNAUTHORIZED` `UNFINISHED_TASKS`
`VALIDATION_FAILED` `VERSION_CONFLICT` `EMAIL_NOT_VERIFIED`

## Scrum

Una capa sobre el tablero (`boards.scrumEnabled`). Un solo sprint activo por tablero. Cerrar con tareas sin
terminar responde 409 `UNFINISHED_TASKS` hasta que el cliente indica `{ unfinished: 'backlog' | 'next', nextSprintId }`.
El burndown sale de `task_events` y cuenta el alcance añadido (`added`).

## Documentos

Contenido TipTap (JSON) más copia en Markdown. Guardado con `baseVersion`: si no coincide, 409 `VERSION_CONFLICT`
y el editor ofrece quedarse con la suya o tomar la nueva. Historial (máx. 50, una versión cada 5 minutos).
Acceso por enlace `none|view|edit` en `/d/<id>`. No hay edición simultánea.

## MCP

`POST /api/mcp` (JSON-RPC), 30 herramientas. Cada una llama al propio router con el token de quien pregunta, así
que hereda sus permisos. `create_document` y `update_document` convierten el Markdown a JSON de TipTap en
`modules/markdown.rs` (CommonMark con tablas, casillas, tachado y avisos; `==resaltado==` y tarjetas `[card](url)`). Crear tokens exige que el espacio tenga `mcpEnabled`; apagarlo corta los existentes (403).
