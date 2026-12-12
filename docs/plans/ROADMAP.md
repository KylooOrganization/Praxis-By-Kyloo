# Plan de migración

El código legacy se lee como especificación de comportamiento, no se traduce línea a línea. Cada fase termina
con pruebas y con la RAM medida.

| Fase | Contenido | Se considera hecha cuando |
|---|---|---|
| F0 | Repo, workspace, CI, migraciones, OpenAPI, i18n | `cargo test` y el e2e vacío pasan en CI |
| F1 | Identidad: Kyloo, Google, sesiones, tokens | Se entra con el emisor falso y con Google real |
| F2 | Espacios, miembros, invitaciones (correo y enlace) | Las cuatro rutas de invitación del alcance funcionan |
| F3 | Proyectos, papeles, tableros, columnas | Regla «ve todos / solo los suyos» probada |
| F4 | Tareas completas | Paridad con el legacy en el recorrido de tarea |
| F5 | Sprints y Scrum | Burndown, WIP y capacidad coinciden con el legacy |
| F6 | Documentos con versiones | Conflicto de versión avisa, no pisa |
| F7 | Chat, presencia, avisos, push | Chat privado y de grupo en vivo |
| F8 | MCP | Las herramientas actuales funcionan con un token |
| F9 | Administración | Panel mínimo |
| F10 | Frontend nuevo (en paralelo desde F2) | Todas las pantallas en es-MX y en |
| F11 | Pulido, PWA, e2e completa, medición de RAM, README | Objetivo de RAM cumplido |

## Estado (2026-12-12)

F0–F10 construidas y comprobadas en local: API (64 pruebas de `test-api.sh`) y la interfaz original adaptada a ella.
**Falta**: que el dueño lo pruebe a mano; entonces se hace el commit inicial único, se publica y se despliega
(Next y Rust como dos servicios, o Next con `API_URL` apuntando a Rust).

Pendiente consciente, fuera de la primera versión: notificaciones push del sistema (el interruptor se retiró de la
interfaz), correo saliente (usa Resend si hay `RESEND_API_KEY`; sin ella solo se muestra el enlace), pruebas e2e con navegador,
OIDC real con Google y Kyloo Accounts (requiere credenciales).

Al cerrar F11 se hace el commit inicial único y se publica en el repo.

Mapa de lo que se descarta del legacy: `assistant`, `billing`, `automation`, `reports`, `collab`,
`permissions` (se reduce a la función de papeles), `gateway` (pasa a ser el router de `praxis-api`).
