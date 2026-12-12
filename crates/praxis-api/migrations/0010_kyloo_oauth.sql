-- Kyloo OAuth: conexiones de clientes de IA al MCP y eventos de identidad ya procesados.

-- Cada vez que una persona autoriza a un cliente de IA (ChatGPT, Claude…) elige con qué
-- organización trabajará. `reference_id` es lo que Praxis le entregó a Kyloo al cerrar el paso
-- de conexión: vuelve como la claim `connection_id` del token de acceso.
create table mcp_connections (
    id              uuid primary key default uuidv7(),
    reference_id    text not null unique,
    user_id         uuid not null references users(id) on delete cascade,
    organization_id uuid not null references organizations(id) on delete cascade,
    client_id       text not null,
    client_name     text not null,
    scopes          text[] not null default '{read,write}',
    created_at      timestamptz not null default now(),
    last_used_at    timestamptz,
    revoked_at      timestamptz
);
create index mcp_connections_user_idx on mcp_connections (user_id) where revoked_at is null;

-- Los eventos de Kyloo llegan más de una vez: el `jti` evita procesarlos dos veces.
create table kyloo_events (
    jti         text primary key,
    event       text not null,
    received_at timestamptz not null default now()
);
