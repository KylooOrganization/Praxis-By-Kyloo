# Permisos

Dos capas independientes. Ser del organización **no** da permisos dentro de un proyecto.

## Papel en el organización

`owner` · `admin` · `member`. Más, por miembro, el interruptor `seesAllProjects` (por defecto **encendido**).

- `owner`/`admin`: ven todos los proyectos y gestionan miembros, ajustes e integraciones del organización. Solo el
  propietario borra el organización y transfiere la propiedad; el propietario no puede salir sin transferirla.
- `member` con «ve todo»: ve todos los proyectos **en solo lectura** (equivale a lector).
- `member` sin «ve todo»: solo ve los proyectos a los que lo agregaron (404 en los demás: no se revela que existen).

## Papel en el proyecto

`admin` > `editor` > `commenter` > `viewer`.

| Papel | Puede |
|---|---|
| viewer | leer |
| commenter | leer, comentar, chatear |
| editor | crear y editar tareas, tableros, documentos |
| admin | además: miembros, ajustes, archivar, eliminar |

El papel efectivo es el mayor entre el de proyecto y el que da el organización (admin del organización ⇒ admin del proyecto).
Un proyecto archivado rechaza toda escritura con `PROJECT_ARCHIVED`.

## Invitaciones

Cuerpo: `{ email?, organizationRole?, projectId?, projectRole? }`.

- Quien ya está en el organización y se invita a un proyecto: se agrega directo (`added: true`).
- Si no: invitación al organización (más proyecto, si se indicó), por correo o por enlace. Caduca a los 7 días.
- Una invitación con correo solo la acepta esa cuenta (`INVITATION_EMAIL_MISMATCH`).

Todo esto lo cubre `scripts/test-api.sh`.
