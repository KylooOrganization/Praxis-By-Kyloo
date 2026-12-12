-- Un espacio no puede repetir nombre dentro de su proyecto.
-- Antes de imponerlo, los duplicados que ya existan se renombran con un sufijo
-- («Secundario (2)») para que la migración no falle ni se pierda nada.
with repetidos as (
    select id,
           row_number() over (partition by project_id, lower(name) order by created_at, id) as n
    from workspaces
)
update workspaces w
set name = w.name || ' (' || r.n || ')'
from repetidos r
where r.id = w.id and r.n > 1;

create unique index workspaces_project_name_idx on workspaces (project_id, lower(name));
