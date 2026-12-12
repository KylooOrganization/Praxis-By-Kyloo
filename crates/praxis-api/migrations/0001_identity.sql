-- Identity: users, linked provider identities, browser sessions, personal tokens.

create table users (
    id          uuid primary key default uuidv7(),
    email       text not null,
    name        text not null default '',
    avatar_url  text,
    locale      text not null default 'es-MX',
    theme       text not null default 'dark',
    presence    text not null default 'AVAILABLE'
                check (presence in ('AVAILABLE','BUSY','IN_MEETING','EATING','AWAY','DO_NOT_DISTURB')),
    is_admin    boolean not null default false,
    suspended   boolean not null default false,
    created_at  timestamptz not null default now(),
    updated_at  timestamptz not null default now()
);
create unique index users_email_key on users (lower(email));

-- One user can sign in through several providers. They are linked by verified email only.
create table identities (
    id             uuid primary key default uuidv7(),
    user_id        uuid not null references users(id) on delete cascade,
    provider       text not null,
    subject        text not null,
    email          text not null,
    email_verified boolean not null default false,
    created_at     timestamptz not null default now(),
    unique (provider, subject)
);
create index identities_user_idx on identities (user_id);

-- Opaque browser sessions. Only the SHA-256 of the token is stored.
create table sessions (
    id           uuid primary key default uuidv7(),
    user_id      uuid not null references users(id) on delete cascade,
    token_hash   bytea not null unique,
    user_agent   text,
    created_at   timestamptz not null default now(),
    last_used_at timestamptz not null default now(),
    expires_at   timestamptz not null
);
create index sessions_user_idx on sessions (user_id);

-- Short-lived state of an in-flight OIDC login (state, nonce, PKCE verifier).
create table oidc_logins (
    state         text primary key,
    provider      text not null,
    nonce         text not null,
    code_verifier text not null,
    redirect_to   text not null default '/',
    created_at    timestamptz not null default now()
);
