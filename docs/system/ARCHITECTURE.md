# Arquitectura

Jerarquía: **Organización → Proyecto → Espacio de trabajo (tableros o documentos) → Tablero → Columna → Tarea**.

## Piezas

| Ruta | Qué es |
|---|---|
| `crates/praxis-api` | El servidor (axum 0.8, sqlx 0.8 con consultas en tiempo de ejecución, tokio). Un solo proceso. |
| `crates/praxis-api/migrations` | SQL numerado, se aplica al arrancar. Postgres 18 (`uuidv7()` nativo). |
| `crates/praxis-oidc` | Cliente OIDC reutilizable (código + PKCE, verificación del `id_token`, `userinfo`). No sabe nada de Praxis. |
| `web` | La interfaz original, como **un solo proyecto Next.js 16** (React 19, Tailwind v4, TipTap 3). Reenvía `/api/*` a Rust (`rewrites()`, variable `API_URL`). |
| `scripts/test-api.sh` | Pruebas de la API contra un servidor en marcha. |

Mismo origen para API y web (Next hace de proxy): la cookie de sesión `praxis_session` es de primera parte, `HttpOnly`, `SameSite=Lax`, sin CORS.

## Módulos del servidor (`src/modules`)

`users`, `organizations`, `workspaces`, `invitations`, `projects`, `boards`, `tasks`, `task_extras` (checklist, comentarios, etiquetas,
enlaces, campos personalizados, adjuntos), `sprints`, `documents`, `chat`, `notifications`, `realtime` (SSE y
presencia), `tokens`, `mcp`, `admin`.

## Tiempo real

Difusión en proceso (`tokio::sync::broadcast`) y un canal SSE en `GET /api/events`. La presencia es el número de
conexiones SSE abiertas por usuario. Un solo proceso por diseño; si algún día hubiera varios, se añadiría
`LISTEN/NOTIFY` detrás de la misma interfaz (`events.rs`).

## Medido

- API en reposo: ~5 MB de RSS (build de desarrollo), ~8,5 MB en release tras la batería de pruebas.
- Binario release: 5,3 MB.
- La interfaz (Next) es un proceso Node aparte; su RAM no se ha medido todavía en producción.

## Arrancar

Ver el README de la raíz. Variables en `.env.example`. En producción `APP_ENV=production` desactiva la entrada de
prueba. `ADMIN_EMAILS` (lista separada por comas) da acceso a `/admin`.
