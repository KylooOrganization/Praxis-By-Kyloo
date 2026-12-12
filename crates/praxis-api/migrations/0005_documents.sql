-- Documents. Saved with an optimistic version number: no simultaneous editing.

create table documents (
    id          uuid primary key default uuidv7(),
    project_id  uuid not null references projects(id) on delete cascade,
    workspace_id uuid not null references workspaces(id) on delete cascade,
    title       text not null default '',
    -- TipTap / ProseMirror JSON.
    content     jsonb not null default '{"type":"doc","content":[]}'::jsonb,
    -- Plain markdown copy, for search and for the MCP.
    markdown    text not null default '',
    version     integer not null default 1,
    -- Who can open it with the link, besides project members: none | view | edit.
    link_access text not null default 'none' check (link_access in ('none', 'view', 'edit')),
    created_by  uuid references users(id) on delete set null,
    updated_by  uuid references users(id) on delete set null,
    created_at  timestamptz not null default now(),
    updated_at  timestamptz not null default now()
);
create index documents_project_idx on documents (project_id, updated_at desc);

create table document_revisions (
    id          uuid primary key default uuidv7(),
    document_id uuid not null references documents(id) on delete cascade,
    version     integer not null,
    title       text not null,
    content     jsonb not null,
    author_id   uuid references users(id) on delete set null,
    created_at  timestamptz not null default now(),
    unique (document_id, version)
);

create table document_assets (
    id          uuid primary key default uuidv7(),
    document_id uuid not null references documents(id) on delete cascade,
    filename    text not null,
    mime_type   text not null,
    data        bytea not null,
    created_at  timestamptz not null default now()
);

create table task_documents (
    task_id     uuid not null references tasks(id) on delete cascade,
    document_id uuid not null references documents(id) on delete cascade,
    primary key (task_id, document_id)
);
