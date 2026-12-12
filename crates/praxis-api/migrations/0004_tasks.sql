-- Tasks and everything that hangs from them.

create table tasks (
    id            uuid primary key default uuidv7(),
    project_id    uuid not null references projects(id) on delete cascade,
    board_id      uuid not null references boards(id) on delete cascade,
    column_id     uuid not null references board_columns(id) on delete cascade,
    -- null = backlog (Scrum boards).
    sprint_id     uuid references sprints(id) on delete set null,
    title         text not null,
    description   text not null default '',
    priority      text not null default 'medium' check (priority in ('low', 'medium', 'high', 'urgent')),
    position      double precision not null default 0,
    due_date      timestamptz,
    estimate      integer check (estimate is null or estimate >= 0),
    reporter_id   uuid references users(id) on delete set null,
    completed_at  timestamptz,
    created_at    timestamptz not null default now(),
    updated_at    timestamptz not null default now()
);
create index tasks_board_idx on tasks (board_id, column_id, position);
create index tasks_project_idx on tasks (project_id);
create index tasks_sprint_idx on tasks (sprint_id);

create table task_assignees (
    task_id     uuid not null references tasks(id) on delete cascade,
    user_id     uuid not null references users(id) on delete cascade,
    assigned_by uuid references users(id) on delete set null,
    assigned_at timestamptz not null default now(),
    primary key (task_id, user_id)
);
create index task_assignees_user_idx on task_assignees (user_id);

create table checklist_items (
    id       uuid primary key default uuidv7(),
    task_id  uuid not null references tasks(id) on delete cascade,
    text     text not null,
    done     boolean not null default false,
    position double precision not null default 0
);
create index checklist_items_task_idx on checklist_items (task_id, position);

create table task_comments (
    id         uuid primary key default uuidv7(),
    task_id    uuid not null references tasks(id) on delete cascade,
    author_id  uuid references users(id) on delete set null,
    body       text not null,
    created_at timestamptz not null default now(),
    edited_at  timestamptz
);
create index task_comments_task_idx on task_comments (task_id, created_at);

create table labels (
    id         uuid primary key default uuidv7(),
    project_id uuid not null references projects(id) on delete cascade,
    name       text not null,
    color      text not null default 'primary',
    created_at timestamptz not null default now(),
    unique (project_id, name)
);

create table task_labels (
    task_id  uuid not null references tasks(id) on delete cascade,
    label_id uuid not null references labels(id) on delete cascade,
    primary key (task_id, label_id)
);

-- Relations between tasks (blocks, relates to, duplicates) and plain URL links.
create table task_links (
    id           uuid primary key default uuidv7(),
    task_id      uuid not null references tasks(id) on delete cascade,
    kind         text not null check (kind in ('url', 'blocks', 'relates', 'duplicates')),
    url          text,
    title        text,
    target_task  uuid references tasks(id) on delete cascade,
    created_by   uuid references users(id) on delete set null,
    created_at   timestamptz not null default now(),
    check ((kind = 'url' and url is not null) or (kind <> 'url' and target_task is not null))
);
create index task_links_task_idx on task_links (task_id);

create table custom_fields (
    id           uuid primary key default uuidv7(),
    project_id   uuid not null references projects(id) on delete cascade,
    name         text not null,
    field_type   text not null check (field_type in
                    ('text', 'number', 'date', 'select', 'multi_select', 'person', 'checkbox', 'url')),
    options      jsonb not null default '[]'::jsonb,
    show_on_card boolean not null default false,
    position     double precision not null default 0,
    created_at   timestamptz not null default now(),
    updated_at   timestamptz not null default now(),
    unique (project_id, name)
);

create table task_field_values (
    task_id  uuid not null references tasks(id) on delete cascade,
    field_id uuid not null references custom_fields(id) on delete cascade,
    value    jsonb not null,
    primary key (task_id, field_id)
);

create table task_attachments (
    id          uuid primary key default uuidv7(),
    task_id     uuid not null references tasks(id) on delete cascade,
    uploaded_by uuid references users(id) on delete set null,
    filename    text not null,
    mime_type   text not null,
    size_bytes  integer not null,
    created_at  timestamptz not null default now()
);
create index task_attachments_task_idx on task_attachments (task_id);
create table task_attachment_blobs (
    attachment_id uuid primary key references task_attachments(id) on delete cascade,
    data          bytea not null
);

-- Append-only history. Feeds the activity feed, burndown and velocity.
create table task_events (
    id          uuid primary key default uuidv7(),
    task_id     uuid not null,
    project_id  uuid not null,
    board_id    uuid not null,
    sprint_id   uuid,
    kind        text not null,
    actor_id    uuid,
    data        jsonb not null default '{}'::jsonb,
    occurred_at timestamptz not null default now()
);
create index task_events_task_idx on task_events (task_id, occurred_at);
create index task_events_sprint_idx on task_events (sprint_id, occurred_at);
