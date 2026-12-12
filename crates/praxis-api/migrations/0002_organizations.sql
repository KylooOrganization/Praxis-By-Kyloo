-- Organizations (the old "organization"), their members and invitations.

create table organizations (
    id          uuid primary key default uuidv7(),
    name        text not null,
    slug        text not null unique,
    mcp_enabled boolean not null default true,
    -- Everybody has one personal organization, created on first sign-in.
    personal    boolean not null default false,
    icon_key    text,
    color       text,
    created_by  uuid references users(id) on delete set null,
    created_at  timestamptz not null default now(),
    updated_at  timestamptz not null default now()
);

create unique index organizations_one_personal_idx on organizations (created_by) where personal;

create table organization_members (
    organization_id          uuid not null references organizations(id) on delete cascade,
    user_id           uuid not null references users(id) on delete cascade,
    role              text not null check (role in ('owner', 'admin', 'member')),
    -- Single permission switch: sees every project of the organization, or only those it belongs to.
    sees_all_projects boolean not null default true,
    joined_at         timestamptz not null default now(),
    primary key (organization_id, user_id)
);
create index organization_members_user_idx on organization_members (user_id);

-- Personal tokens (MCP). Bound to one organization.
create table personal_tokens (
    id           uuid primary key default uuidv7(),
    user_id      uuid not null references users(id) on delete cascade,
    organization_id     uuid not null references organizations(id) on delete cascade,
    name         text not null,
    prefix       text not null,
    token_hash   bytea not null unique,
    -- What the token may do: read (always), write (POST/PUT/PATCH) and delete (DELETE).
    scopes       text[] not null default '{read}',
    expires_at   timestamptz,
    created_at   timestamptz not null default now(),
    last_used_at timestamptz,
    revoked_at   timestamptz
);
create index personal_tokens_user_idx on personal_tokens (user_id);
