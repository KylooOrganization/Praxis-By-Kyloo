-- Projects, their members, boards, columns and sprints.

create table projects (
    id          uuid primary key default uuidv7(),
    organization_id    uuid not null references organizations(id) on delete cascade,
    name        text not null,
    -- Global: it is what goes in the URL (`/projects/<slug>`).
    slug        text not null unique,
    description text not null default '',
    icon_key    text,
    color       text,
    archived    boolean not null default false,
    created_by  uuid references users(id) on delete set null,
    created_at  timestamptz not null default now(),
    updated_at  timestamptz not null default now()
);
create index projects_organization_idx on projects (organization_id);

create table project_members (
    project_id uuid not null references projects(id) on delete cascade,
    user_id    uuid not null references users(id) on delete cascade,
    role       text not null check (role in ('admin', 'editor', 'commenter', 'viewer')),
    joined_at  timestamptz not null default now(),
    primary key (project_id, user_id)
);
create index project_members_user_idx on project_members (user_id);

-- An invitation targets a organization, optionally with a project to join at the same time.
-- `email` null means a shareable link. Only the token hash is stored.
create table invitations (
    id           uuid primary key default uuidv7(),
    organization_id     uuid not null references organizations(id) on delete cascade,
    project_id   uuid references projects(id) on delete cascade,
    project_role text check (project_role in ('admin', 'editor', 'commenter', 'viewer')),
    organization_role   text not null default 'member' check (organization_role in ('admin', 'member')),
    email        text,
    token_hash   bytea not null unique,
    invited_by   uuid references users(id) on delete set null,
    status       text not null default 'pending'
                 check (status in ('pending', 'accepted', 'rejected', 'revoked')),
    expires_at   timestamptz not null,
    created_at   timestamptz not null default now(),
    resolved_at  timestamptz,
    resolved_by  uuid references users(id) on delete set null
);
create index invitations_organization_idx on invitations (organization_id);
create index invitations_email_idx on invitations (lower(email)) where status = 'pending';

-- A workspace groups what a project works on: boards or documents, never both.
create table workspaces (
    id         uuid primary key default uuidv7(),
    project_id uuid not null references projects(id) on delete cascade,
    name       text not null,
    kind       text not null check (kind in ('BOARDS', 'DOCUMENTS')),
    position   double precision not null default 0,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create index workspaces_project_idx on workspaces (project_id, position);

create table boards (
    id            uuid primary key default uuidv7(),
    project_id    uuid not null references projects(id) on delete cascade,
    workspace_id  uuid not null references workspaces(id) on delete cascade,
    name          text not null,
    position      double precision not null default 0,
    scrum_enabled boolean not null default false,
    created_at    timestamptz not null default now(),
    unique (project_id, name)
);

create table board_columns (
    id        uuid primary key default uuidv7(),
    board_id  uuid not null references boards(id) on delete cascade,
    name      text not null,
    position  double precision not null,
    color     text not null default 'primary',
    -- Marks where work ends. Tasks entering it get `completed_at`.
    is_done   boolean not null default false,
    -- Soft work-in-progress limit: warns, never blocks.
    wip_limit integer check (wip_limit is null or wip_limit > 0)
);
create index board_columns_board_idx on board_columns (board_id, position);

create table sprints (
    id          uuid primary key default uuidv7(),
    board_id    uuid not null references boards(id) on delete cascade,
    name        text not null,
    goal        text,
    status      text not null default 'planned' check (status in ('planned', 'active', 'completed')),
    start_date  date,
    end_date    date,
    started_at  timestamptz,
    closed_at   timestamptz,
    -- What closing left behind: finished, points, carried over, returned to backlog.
    close_summary jsonb,
    created_at  timestamptz not null default now()
);
-- At most one active sprint per board.
create unique index sprints_one_active_idx on sprints (board_id) where status = 'active';
create index sprints_board_idx on sprints (board_id);
