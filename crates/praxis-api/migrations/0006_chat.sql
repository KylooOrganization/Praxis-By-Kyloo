-- Chat (project group channels and private conversations), notifications and push.

create table chat_channels (
    id         uuid primary key default uuidv7(),
    kind       text not null check (kind in ('project', 'direct')),
    project_id uuid references projects(id) on delete cascade,
    -- Direct conversations: "<smaller user id>:<larger user id>".
    direct_key text unique,
    created_at timestamptz not null default now(),
    check ((kind = 'project' and project_id is not null) or (kind = 'direct' and direct_key is not null))
);
create unique index chat_channels_project_key on chat_channels (project_id) where kind = 'project';

create table chat_channel_members (
    channel_id   uuid not null references chat_channels(id) on delete cascade,
    user_id      uuid not null references users(id) on delete cascade,
    last_read_at timestamptz not null default now(),
    muted        boolean not null default false,
    primary key (channel_id, user_id)
);

create table chat_messages (
    id         uuid primary key default uuidv7(),
    channel_id uuid not null references chat_channels(id) on delete cascade,
    author_id  uuid references users(id) on delete set null,
    body       text not null default '',
    reply_to   uuid references chat_messages(id) on delete set null,
    created_at timestamptz not null default now(),
    edited_at  timestamptz,
    deleted_at timestamptz,
    pinned_at  timestamptz,
    pinned_by  uuid references users(id) on delete set null
);
create index chat_messages_channel_idx on chat_messages (channel_id, created_at desc);

create table chat_reactions (
    message_id uuid not null references chat_messages(id) on delete cascade,
    user_id    uuid not null references users(id) on delete cascade,
    emoji      text not null,
    primary key (message_id, user_id, emoji)
);

create table chat_attachments (
    id         uuid primary key default uuidv7(),
    message_id uuid references chat_messages(id) on delete cascade,
    uploaded_by uuid references users(id) on delete set null,
    filename   text not null,
    mime_type  text not null,
    size_bytes integer not null,
    data       bytea not null,
    created_at timestamptz not null default now()
);
create index chat_attachments_message_idx on chat_attachments (message_id);

create table notifications (
    id         uuid primary key default uuidv7(),
    user_id    uuid not null references users(id) on delete cascade,
    kind       text not null,
    data       jsonb not null default '{}'::jsonb,
    read_at    timestamptz,
    created_at timestamptz not null default now()
);
create index notifications_user_idx on notifications (user_id, created_at desc);

create table push_subscriptions (
    id         uuid primary key default uuidv7(),
    user_id    uuid not null references users(id) on delete cascade,
    endpoint   text not null unique,
    p256dh     text not null,
    auth       text not null,
    created_at timestamptz not null default now()
);
