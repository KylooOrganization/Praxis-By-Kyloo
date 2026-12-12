# Praxis — arquitectura

## Principios

1. **Un binario, un proceso, un Postgres.** Sin colas externas, sin Redis, sin microservicios.
2. **Cada cosa se hace una vez.** Un solo modelo de permisos, una sola tabla de invitaciones, un solo
   mecanismo de tiempo real.
3. **El compilador impone las fronteras.** Módulos con interfaz pública pequeña; nada llega a las tablas de
   otro módulo.
4. **Lo que no se usa no existe.** No hay código «por si acaso».
5. **Presupuesto de RAM**: backend ≤ 50 MB en reposo; stack completo ≈ 430 MB incluido Kyloo Accounts.

## Pila

| Capa | Elección | Motivo |
|---|---|---|
| Lenguaje | Rust (estable) | RAM baja, tipos fuertes, un solo binario |
| HTTP | `axum` + `tokio` | SSE y WebSocket nativos, ecosistema `tower` |
| Base de datos | PostgreSQL + `sqlx` | Consultas comprobadas en compilación; migraciones SQL a mano |
| OpenAPI | `utoipa` | De ahí salen los tipos del frontend; no hay contrato escrito a mano |
| Identidad | OIDC genérico (`kyloo-auth`, crate propio) | El mismo código sirve para Kyloo Accounts y Google |
| Tiempo real | SSE + `LISTEN/NOTIFY` de Postgres | Sin broker; un solo proceso por ahora, y si algún día hay más de uno ya funciona |
| MCP | `rmcp` | SDK oficial de Rust |
| Correo | Resend (HTTP) | Solo invitaciones |
| Frontend | Next 16 + React 19 + Tailwind v4 | Se reaprovechan componentes; se revisa más adelante si pasa a SPA |
| i18n | `next-intl` en el frontend, catálogos de mensajes de error con código en el backend | es-MX y en |

## Estructura del repositorio

```
crates/
  praxis-api/        el binario: rutas, módulos de dominio, migraciones
  kyloo-auth/        cliente OIDC reutilizable (verificación JWKS, userinfo); publicable
web/                 Next
e2e/                 Playwright
docs/
```

Un solo crate de aplicación a propósito: compilar en una máquina de 8 GB es el cuello de botella, y partir
en muchos crates multiplica enlazados. Los módulos se separan por carpetas y visibilidad (`pub(crate)`).

## Módulos de `praxis-api`

`identity` (usuarios, identidades, sesiones, tokens personales) · `spaces` (espacios, miembros,
invitaciones) · `projects` (proyectos, miembros, papeles) · `boards` (tableros, columnas) · `tasks`
(tareas y todo lo que cuelga) · `sprints` · `documents` · `chat` · `notifications` (bandeja, push, presencia)
· `mcp` · `admin`.

Regla: `spaces`, `projects` y `identity` son la base; el resto depende de ellos y no entre sí, salvo `tasks`
→ `boards` y `documents` ↔ `tasks` por enlaces.

## Identidad

- Dos proveedores OIDC configurables por variables de entorno: `KYLOO_ISSUER` y `GOOGLE`. El flujo es el mismo:
  código con PKCE, verificación del `id_token` por JWKS, y `userinfo` para el correo (el `id_token` de Kyloo
  Accounts no lo trae).
- Tabla `identities (provider, subject)` única. Un usuario se enlaza a una identidad existente **solo si el
  proveedor marca el correo como verificado**.
- Sesión: cookie `httpOnly` con identificador opaco guardado en Postgres. Sin JWT propio de 15 minutos ni
  refresh: la sesión se renueva sola mientras se usa.
- Tokens personales para MCP: se guardan con hash; se muestran una sola vez.
- **Pruebas sin Google**: en perfil de desarrollo hay un emisor OIDC falso incluido en `kyloo-auth::testing`;
  el e2e entra por él.

## Permisos

Una sola función por petición resuelve `(usuario, proyecto) → Papel` en una consulta, con este orden:
miembro del proyecto → papel propio; si no, miembro del espacio con «ve todos» → `Lector`; si no, nada.
Todas las rutas de proyecto pasan por un extractor `ProjectAccess<Papel mínimo>`. No hay diccionarios de
booleanos ni capas.

## Tiempo real

Cada escritura relevante hace `NOTIFY` con un identificador de evento mínimo. Un único *listener* en el
proceso lo reparte a las conexiones SSE suscritas. Los clientes piden el dato por la API normal: el evento
no lleva contenido, así que no puede filtrar nada que el permiso no permitiría.

## Adjuntos

Se guardan en Postgres (`bytea`, en tablas aparte) con tope por archivo. Evita un almacén de objetos y un
servicio más; es lo que ya hacía la versión anterior. Se revisa si el volumen crece.

## Frontend

Se parte de lo existente, quitando pantallas muertas y ajustando a la jerarquía y a los papeles nuevos. La
nueva interfaz de miembros y papeles (tabla con selector por fila y descripción de una línea por papel) se
diseña desde cero. Los tipos de la API se generan del OpenAPI.

## Entornos y ramas

- `main` es producción; `develop` es integración; ramas cortas `feature/*` y `fix/*`.
- Conventional Commits en español. El historial arranca con **un único commit inicial** cuando la versión esté
  pulida en local.
- CI: formato, `clippy`, pruebas, e2e. Entornos de PR en Railway.

## Decisiones abiertas

1. ¿Next sigue como proceso aparte o pasa a SPA servida por el binario? (Ahorra ~100 MB y un servicio.)
2. Dónde viven las sesiones del navegador cuando el frontend y la API están en dominios distintos: proxy en
   Next o mismo origen.
3. Ruta de migración de Kyloo Accounts a «solo Google».
