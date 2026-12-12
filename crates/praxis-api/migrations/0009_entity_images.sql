-- Imagen de un proyecto o de una organización. Se guarda en la base: el contenedor no tiene disco persistente.
create table entity_images (
    kind        text not null check (kind in ('project', 'organization')),
    entity_id   uuid not null,
    mime_type   text not null,
    data        bytea not null,
    updated_at  timestamptz not null default now(),
    primary key (kind, entity_id)
);
