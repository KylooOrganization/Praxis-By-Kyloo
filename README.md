# Praxis

Gestor de proyectos libre y gratuito de Kyloo: espacios, tableros Kanban con sprints (Scrum opcional), documentos,
chat y servidor MCP. La API es un solo binario de Rust (en reposo, unos 10 MB de RAM) y la interfaz es una sola
aplicación Next.js que le reenvía `/api/*`.

## Arrancar en local

Requisitos: Rust estable, Node 22 con pnpm, Docker.

```bash
cp .env.example .env          # ajusta los valores si hace falta
docker compose up -d          # Postgres 18
cargo run -p praxis-api       # la API en http://localhost:8787 (aplica las migraciones al arrancar)
(cd web && pnpm install && pnpm dev)   # la interfaz en http://localhost:4100
```

Se abre `http://localhost:4100`. En desarrollo (`APP_ENV=development`) hay entrada de prueba con cualquier correo en
`/auth/login`. `PUBLIC_URL` del servidor Rust debe ser el origen de Next (el flujo OIDC vuelve a él).

## Pruebas

```bash
./scripts/test-api.sh         # 64 comprobaciones de permisos, invitaciones, sprints, documentos, chat, campos y MCP
                              # (contra un servidor en marcha)
cd web && node_modules/.bin/tsc --noEmit
```

## Documentación

- [`docs/system/`](docs/system/) — lo que existe y está comprobado.
- [`docs/plans/`](docs/plans/) — lo que se planea.
- [`docs/README.md`](docs/README.md) — las reglas de la documentación.
- [`AGENTS.md`](AGENTS.md) — convenciones para quien programe aquí (inglés en el código, español en la prosa).
