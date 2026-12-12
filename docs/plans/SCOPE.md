# Praxis — alcance de la versión nueva

Praxis es un gestor de proyectos gratuito y de código abierto: espacios, proyectos, tableros Kanban con
sprints, documentos, chat y un servidor MCP. Esta versión reemplaza a la anterior
(microservicios en TypeScript, archivada como *legacy*) y nace con un objetivo: **consumir poca RAM y
tener una base de código pequeña, donde cada línea sirva a una función que existe**.

## Jerarquía

```
Espacio ─┬─ Miembros (propietario · administrador · miembro)
         └─ Proyectos ─┬─ Miembros (administrador · editor · comentarista · lector)
                       ├─ Tableros ─ Columnas ─ Tareas
                       ├─ Sprints
                       ├─ Documentos
                       └─ Chat del proyecto
Chats privados entre personas que comparten espacio.
```

«Espacio» es lo que en la versión anterior se llamaba organización. Se elimina el nivel intermedio de
«espacios» dentro del proyecto.

## Qué entra

| Área | Alcance |
|---|---|
| Identidad | Entrar con Kyloo Accounts (OIDC) y, como alternativa, directamente con Google. **Sin contraseñas.** Un usuario puede tener varias identidades, enlazadas por correo verificado |
| Espacios | Crear, renombrar, miembros, ajuste «ve todos los proyectos / solo aquellos a los que pertenece» |
| Invitaciones | Por correo y por enlace con caducidad, a un espacio o a un proyecto (ver abajo) |
| Proyectos | Crear, archivar, miembros con papel, ajustes |
| Tableros | Columnas, tareas, orden, filtros |
| Tareas | Responsables, prioridad, fechas, checklist, comentarios, etiquetas, enlaces entre tareas, campos personalizados, adjuntos, historial |
| Sprints y Scrum | Backlog, sprints, estimación, burndown, WIP blando, capacidad |
| Documentos | Editor de bloques (TipTap), versiones, compartir por enlace, vinculados a tareas. **Sin edición simultánea**: guardado con control de versión y aviso de conflicto |
| Chat | Grupal por proyecto y privado; reacciones y adjuntos; presencia; avisos en vivo |
| Avisos | Bandeja, tiempo real, notificaciones push (PWA) |
| MCP | Servidor MCP con tokens personales |
| Administración | Panel mínimo para el dueño de la instancia |
| Idiomas | Español (México) e inglés desde el primer día |
| Temas | Oscuro y claro |

## Qué se queda fuera (y no vuelve)

PRAX y todo lo suyo · analítica y la recolección de datos para PRAX · facturación, Stripe, planes, cuotas y
asientos · automatizaciones (Reglas) · edición simultánea de documentos · Redis · contraseñas, verificación de
correo y recuperación · Alexa · Multi-Zones · copias de seguridad programadas.

## Permisos

**Espacio.** Tres papeles fijos.
- *Propietario*: todo, incluido borrar el espacio.
- *Administrador*: gestionar miembros e invitaciones, crear proyectos.
- *Miembro*: ver los proyectos que el espacio permita y crear proyectos propios.

Un único ajuste por miembro: **ve todos los proyectos** (por defecto) **o solo aquellos a los que pertenece**.
Ser miembro del espacio no da ningún permiso *dentro* de un proyecto: eso lo decide el papel en el proyecto.

**Proyecto.** Cuatro papeles predefinidos, sin permisos sueltos.

| Papel | Puede |
|---|---|
| Administrador | Todo en el proyecto: miembros, ajustes, archivar, borrar |
| Editor | Crear y editar tareas, tableros, sprints y documentos; escribir en el chat |
| Comentarista | Ver y comentar |
| Lector | Ver |

Quien ve un proyecto sin pertenecer a él (porque el espacio se lo permite) lo ve como **lector**.

## Invitaciones

1. A un **proyecto**: si la persona ya es miembro del espacio, se añade directamente. Si no, es una invitación
   al espacio **y** al proyecto: al aceptar entra en los dos.
2. A un **espacio**: por correo o por enlace.
3. Si el correo ya tiene cuenta, la invitación aparece en su bandeja y puede aceptarla desde ahí; si no, se
   registra con Kyloo o Google y entra.
4. Las invitaciones caducan y se pueden revocar. Una invitación por correo solo la acepta quien tenga ese
   correo verificado.
