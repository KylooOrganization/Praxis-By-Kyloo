#!/usr/bin/env bash
# Pruebas de la API contra un servidor en marcha (APP_ENV=development, para el login de desarrollo).
# Cubre lo que más cuesta si falla: permisos por rol, aislamiento entre espacios, invitaciones,
# reglas de sprint, conflicto de versión en documentos y chats privados.
#   BASE=http://localhost:8787 ./scripts/test-api.sh
set -u
BASE="${BASE:-http://localhost:8787}/api"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
PASS=0; FAIL=0
RUN="$(date +%s)$RANDOM"

jget() { python3 -c "import sys,json
try:
  d=json.load(sys.stdin)
except Exception:
  d=None
print($1)" 2>/dev/null; }

# call <user> <METHOD> <path> [json]  -> imprime el cuerpo; el código HTTP queda en $TMP/code
# (se usa un archivo porque `call` suele correr dentro de $(...), un subproceso)
call() {
  local u=$1 m=$2 p=$3 b=${4:-}
  local args=(-s -o "$TMP/body" -w '%{http_code}' -b "$TMP/$u" -X "$m" "$BASE$p")
  [ -n "$b" ] && args+=(-H 'content-type: application/json' -d "$b")
  curl "${args[@]}" > "$TMP/code"; cat "$TMP/body"
}
login() { curl -s -c "$TMP/$1" -X POST "$BASE/auth/dev-login" -H 'content-type: application/json' -d "{\"email\":\"$1.$RUN@test.dev\",\"name\":\"$1\"}" | jget "d['userId']"; }
expect() { # expect <descripcion> <codigo esperado>
  CODE=$(cat "$TMP/code")
  if [ "$CODE" = "$2" ]; then PASS=$((PASS+1)); else FAIL=$((FAIL+1)); echo "FAIL: $1 (esperaba $2, llegó $CODE) $(head -c 160 "$TMP/body")"; fi
}
expect_code() { # expect_code <descripcion> <codigo de error esperado en el cuerpo>
  local got; got=$(jget "d['error']['code']" < "$TMP/body")
  if [ "$got" = "$2" ]; then PASS=$((PASS+1)); else FAIL=$((FAIL+1)); echo "FAIL: $1 (esperaba código $2, llegó $got)"; fi
}

ANA=$(login ana); BOB=$(login bob); CAROL=$(login carol); DAN=$(login dan)

# --- Espacio, proyecto, tablero ---
SP=$(call ana POST /organizations '{"name":"Acme"}' | jget "d['id']"); expect "crear espacio" 200
P=$(call ana POST /organizations/$SP/projects '{"name":"Web"}' | jget "d['id']"); expect "crear proyecto" 200
BOARD=$(call ana GET /projects/$P/boards | jget "d[0]['id']")
COL=$(call ana GET /projects/$P/boards | jget "d[0]['columns'][0]['id']")
DONE=$(call ana GET /projects/$P/boards | jget "d[0]['columns'][2]['id']")

# --- Aislamiento: quien no es del espacio no ve ni que existe ---
call bob GET /projects/$P >/dev/null; expect "ajeno al espacio: proyecto oculto" 404
call dan GET /boards/$BOARD/tasks >/dev/null; expect "ajeno al espacio: tablero oculto" 404

# --- Invitaciones ---
INV=$(call ana POST /organizations/$SP/invitations "{\"email\":\"bob.$RUN@test.dev\",\"projectId\":\"$P\",\"projectRole\":\"viewer\"}")
TOKEN=$(echo "$INV" | jget "d['token']")
call bob GET /invitations/preview/$TOKEN >/dev/null; expect "vista previa de invitación" 200
call carol POST /invitations/accept/$TOKEN >/dev/null; expect "invitación por correo no vale para otro correo" 403
call bob POST /invitations/accept/$TOKEN >/dev/null; expect "aceptar invitación" 200
call bob POST /invitations/accept/$TOKEN >/dev/null; expect "invitación ya usada" 404

# --- Roles de proyecto ---
call bob GET /projects/$P >/dev/null; expect "viewer ve el proyecto" 200
call bob POST /boards/$BOARD/tasks "{\"title\":\"x\",\"columnId\":\"$COL\"}" >/dev/null; expect "viewer no crea tareas" 403
call bob PATCH /projects/$P/members/$BOB '{"role":"admin"}' >/dev/null; expect "viewer no se promueve" 403
call ana PATCH /projects/$P/members/$BOB '{"role":"editor"}' >/dev/null; expect "admin cambia rol" 200
T=$(call bob POST /boards/$BOARD/tasks "{\"title\":\"Tarea\",\"columnId\":\"$COL\"}" | jget "d['id']"); expect "editor crea tarea" 200
call bob DELETE /projects/$P >/dev/null; expect "editor no borra proyecto" 403
call ana PATCH /projects/$P/members/$BOB '{"role":"commenter"}' >/dev/null
call bob POST /tasks/$T/comments '{"body":"hola"}' >/dev/null; expect "commenter comenta" 200
call bob PATCH /tasks/$T '{"title":"cambio"}' >/dev/null; expect "commenter no edita" 403

# --- Miembro de espacio sin proyecto, y el interruptor «ve todo» ---
call ana POST /organizations/$SP/invitations "{\"email\":\"carol.$RUN@test.dev\"}" >/dev/null
TOKEN=$(call ana POST /organizations/$SP/invitations '{}' | jget "d['token']")
call carol POST /invitations/accept/$TOKEN >/dev/null; expect "carol entra al espacio por enlace" 200
# Por defecto un miembro nuevo ve todos los proyectos; se apaga para probar el aislamiento.
call ana PATCH /organizations/$SP/members/$CAROL '{"seesAllProjects":false}' >/dev/null; expect "apagar «ve todo»" 200
call carol GET /projects/$P >/dev/null; expect "miembro sin permiso de ver todo: proyecto oculto" 404
call ana PATCH /organizations/$SP/members/$CAROL '{"seesAllProjects":true}' >/dev/null; expect "activar «ve todo»" 200
call carol GET /projects/$P >/dev/null; expect "con «ve todo» ve el proyecto" 200
call carol POST /boards/$BOARD/tasks '{"title":"no"}' >/dev/null; expect "«ve todo» solo da lectura" 403
call carol PATCH /organizations/$SP/members/$BOB '{"role":"admin"}' >/dev/null; expect "miembro no cambia roles del espacio" 403

# --- Invitar a quien ya está en el espacio lo agrega directo ---
R=$(call ana POST /organizations/$SP/invitations "{\"email\":\"carol.$RUN@test.dev\",\"projectId\":\"$P\",\"projectRole\":\"editor\"}" | jget "d['added']")
[ "$R" = "True" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: invitar a un miembro existente debía agregarlo directo"; }
call carol POST /boards/$BOARD/tasks '{"title":"ya sí"}' >/dev/null; expect "tras agregarla puede crear" 200

# --- Archivado ---
call ana POST /projects/$P/archive '{"archived":true}' >/dev/null; expect "archivar" 200
call carol POST /boards/$BOARD/tasks '{"title":"no"}' >/dev/null; expect "archivado no admite escrituras" 403
expect_code "código de archivado" PROJECT_ARCHIVED
call ana POST /projects/$P/archive '{"archived":false}' >/dev/null

# --- Scrum ---
call ana PATCH /boards/$BOARD '{"scrumEnabled":true}' >/dev/null; expect "activar Scrum" 200
S1=$(call ana POST /boards/$BOARD/sprints '{"name":"S1"}' | jget "d['id']")
S2=$(call ana POST /boards/$BOARD/sprints '{"name":"S2"}' | jget "d['id']")
call ana POST /sprints/$S1/start '{"endDate":"2099-01-01"}' >/dev/null; expect "iniciar sprint" 200
call ana POST /sprints/$S2/start '{"endDate":"2099-01-01"}' >/dev/null; expect "un solo sprint activo" 409
T2=$(call ana POST /boards/$BOARD/tasks '{"title":"en sprint","estimate":3}' | jget "d['id']")
SPR=$(call ana GET /tasks/$T2 | jget "d['task']['sprintId']")
[ "$SPR" = "$S1" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: la tarea nueva debía entrar al sprint activo"; }
call ana POST /sprints/$S1/close '{"resolutions":[]}' >/dev/null; expect "cerrar con pendientes pregunta" 409
expect_code "código de pendientes" SPRINT_HAS_PENDING_TASKS
RES=$(jget "json.dumps([{'taskId':t['id'],'action':'backlog'} for t in d['error']['details']['pending']])" < "$TMP/body")
call ana POST /tasks/$T2/move "{\"columnId\":\"$DONE\"}" >/dev/null; expect "mover a terminado" 200
call ana POST /sprints/$S1/close "{\"resolutions\":$RES}" >/dev/null; expect "cerrar al backlog" 200
call ana GET "/boards/$BOARD/tasks?sprint=backlog" >/dev/null; expect "listar backlog" 200

# --- Documentos: conflicto de versión ---
D=$(call ana POST /projects/$P/documents '{"title":"Notas"}' | jget "d['id']")
DOC='{"type":"doc","content":[{"type":"paragraph"}]}'
call ana PUT /documents/$D "{\"content\":$DOC,\"markdown\":\"a\",\"baseVersion\":1}" >/dev/null; expect "guardar documento" 200
call ana PUT /documents/$D "{\"content\":$DOC,\"markdown\":\"b\",\"baseVersion\":1}" >/dev/null; expect "versión vieja" 409
expect_code "código de conflicto" VERSION_CONFLICT
call dan GET /documents/$D >/dev/null; expect "documento privado oculto" 404
call ana PUT /documents/$D/sharing '{"linkAccess":"view"}' >/dev/null
call dan GET /documents/$D >/dev/null; expect "con enlace de lectura, cualquiera con sesión lo ve" 200
call dan PUT /documents/$D "{\"content\":$DOC,\"markdown\":\"x\",\"baseVersion\":2}" >/dev/null; expect "enlace de lectura no edita" 403

# --- Campos personalizados ---
FLD=$(call ana POST /projects/$P/fields '{"name":"Riesgo","type":"SELECT","options":[{"name":"Alto"},{"name":"Bajo"}]}' | jget "d['id']"); expect "crear campo de selección" 200
OPT=$(call ana GET /projects/$P/fields | jget "d[0]['options'][0]['id']")
call ana PUT /tasks/$T/fields/$FLD "{\"value\":\"$OPT\"}" >/dev/null; expect "valor de selección por id" 200
call ana PUT /tasks/$T/fields/$FLD '{"value":"inventado"}' >/dev/null; expect "valor fuera de las opciones" 422
call ana PATCH /projects/$P/fields/$FLD '{"order":3,"showOnCard":true}' >/dev/null; expect "editar campo anidado" 200
call ana DELETE /projects/$P/fields/$FLD >/dev/null; expect "borrar campo" 200

# --- Chat ---
call ana GET "/me/chats/$BOB/messages" >/dev/null; expect "chat privado entre compañeros" 200
call ana GET "/me/chats/$DAN/messages" >/dev/null; expect "chat privado sin organización en común" 404
call ana POST /projects/$P/chat/messages '{"body":"hola equipo"}' >/dev/null; expect "mensaje de proyecto" 200
call dan GET /projects/$P/chat/messages >/dev/null; expect "chat de proyecto oculto a ajenos" 404
MSG=$(call ana GET /projects/$P/chat/messages | jget "d['items'][0]['id']")
call ana POST /projects/$P/chat/messages/$MSG/react '{"emoji":"👍","on":true}' >/dev/null; expect "reaccionar" 200
call ana POST /projects/$P/chat/messages/$MSG/pin '{"on":true}' >/dev/null; expect "fijar mensaje" 200
call ana GET "/projects/$P/chat/messages?pinned=true" >/dev/null; expect "lista de fijados" 200
call ana GET /me/chats/projects >/dev/null; expect "lista de chats de proyecto" 200
call ana GET /me/chats/contacts >/dev/null; expect "contactos para chat privado" 200

# --- Tokens personales (MCP) ---
SP2=$(call dan POST /organizations '{"name":"Otro"}' | jget "d['id']")
TOK=$(call ana POST /me/tokens "{\"name\":\"t\",\"organizationId\":\"$SP\"}" | jget "d['token']")
mcp() { curl -s -H "authorization: Bearer $TOK" -H 'content-type: application/json' -X POST "$BASE/mcp" -d "$1"; }
N=$(mcp '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | jget "len(d['result']['tools'])")
[ "${N:-0}" -ge 20 ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: tools/list devolvió $N"; }
ERR=$(mcp "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"get_project\",\"arguments\":{\"projectId\":\"$P\"}}}" | jget "d['result']['isError']")
[ "$ERR" = "False" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: el token debía leer su espacio"; }
TOK2=$(call dan POST /me/tokens "{\"name\":\"t\",\"organizationId\":\"$SP2\"}" | jget "d['token']")
ERR=$(curl -s -H "authorization: Bearer $TOK2" -H 'content-type: application/json' -X POST "$BASE/mcp" -d "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"get_project\",\"arguments\":{\"projectId\":\"$P\"}}}" | jget "d['result']['isError']")
[ "$ERR" = "True" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: un token de otro espacio no debe ver este proyecto"; }
call ana PATCH /organizations/$SP '{"mcpEnabled":false}' >/dev/null
CODE=$(curl -s -o /dev/null -w '%{http_code}' -H "authorization: Bearer $TOK" -H 'content-type: application/json' -X POST "$BASE/mcp" -d '{"jsonrpc":"2.0","id":4,"method":"tools/list"}')
[ "$CODE" = "403" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: con MCP apagado el token debía dar 403 (dio $CODE)"; }

# --- Contratos que usa la interfaz (cada uno falló alguna vez al conectar la web con la API) ---
WS=$(call ana GET /projects/$P/workspaces | jget "d[0]['id']")
call ana GET /workspaces/$WS | jget "d['name']" >/dev/null; expect "leer un espacio" 200
BNEW=$(call ana POST /workspaces/$WS/boards '{"name":"Otro tablero"}' | jget "d['id']"); expect "crear tablero desde el espacio" 200
call ana DELETE /boards/$BNEW >/dev/null
call ana POST /projects/$P/workspaces '{"name":"Zeta","kind":"BOARDS"}' >/dev/null; expect "crear espacio" 200
NAME=$(call ana POST /projects/$P/workspaces '{"name":"zeta","kind":"BOARDS"}' | jget "d.get('error',{}).get('code')"); expect "espacio repetido (sin distinguir mayúsculas)" 409
TASK=$(call ana POST /boards/$BOARD/tasks "{\"title\":\"Contrato\",\"columnId\":\"$COL\"}" | jget "d['id']")
LINK=$(call ana POST /tasks/$TASK/links '{"url":"https://example.com","title":"ej"}' | jget "d['url']+'|'+d['taskId']"); expect "enlace web (sin kind)" 200
[ "$LINK" = "https://example.com|$TASK" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: el enlace debe volver completo ($LINK)"; }
DOC=$(call ana POST /workspaces/$(call ana GET /projects/$P/workspaces | jget "[w['id'] for w in d if w['kind']=='DOCUMENTS'][0]")/documents '{"title":"Nota"}' | jget "d['id']")
N=$(call ana POST /tasks/$TASK/documents "{\"documentId\":\"$DOC\"}" | jget "len(d)"); expect "vincular documento a tarea" 200
[ "$N" = "1" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: debía haber 1 documento vinculado ($N)"; }
call ana GET /tasks/$TASK/documents >/dev/null; expect "documentos vinculados" 200
# Imagen de proyecto: solo imágenes, y la URL cambia al sustituirla
printf '\x89PNG\r\n\x1a\n' > "$TMP/i.png"
curl -s -o "$TMP/body" -w '%{http_code}' -b "$TMP/ana" -F "file=@$TMP/i.png;type=image/png" "$BASE/projects/$P/image" > "$TMP/code"; expect "subir imagen de proyecto" 200
curl -s -o "$TMP/body" -w '%{http_code}' -b "$TMP/ana" -F "file=@$TMP/i.png;type=text/plain" "$BASE/projects/$P/image" > "$TMP/code"; expect "una imagen que no es imagen se rechaza" 422
call ana GET /projects/$P >/dev/null; U=$(jget "d['imageUrl']" < "$TMP/body")
[ -n "$U" ] && [ "$U" != "None" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: el proyecto debía traer imageUrl"; }
call ana DELETE /projects/$P/image >/dev/null; expect "quitar imagen" 200
# Hilo del chat: una respuesta con enHilo no aparece en la conversación general
RID=$(call ana POST /projects/$P/chat/messages '{"body":"raíz"}' | jget "d['id']")
call ana POST /projects/$P/chat/messages "{\"body\":\"en hilo\",\"replyToId\":\"$RID\",\"enHilo\":true}" >/dev/null; expect "responder en un hilo" 200
HIDDEN=$(call ana GET /projects/$P/chat/messages | jget "[m['body'] for m in d['items']].count('en hilo')")
[ "$HIDDEN" = "0" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: la respuesta de hilo salía en la conversación general"; }
# Sprint: las fechas viajan como día y lo pendiente puede pasar al siguiente sprint
call ana POST /sprints/$S2/tasks "{\"taskIds\":[\"$TASK\"]}" >/dev/null; expect "añadir tareas al sprint" 200
call ana POST /sprints/$S2/start '{"startDate":"2026-12-12","endDate":"2026-12-25"}' >/dev/null; expect "empezar sprint con fechas de día" 200
call ana POST /sprints/$S2/close "{\"resolutions\":[{\"taskId\":\"$TASK\",\"action\":\"nextSprint\"}],\"nextName\":\"S3\"}" >/dev/null; expect "cerrar pasando la tarea al siguiente" 200
CS=$(call ana GET /boards/$BOARD/sprints | jget "[s['name']+':'+s['status'] for s in d]")
echo "$CS" | grep -q "S3:PLANNED" && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: debía crearse S3 planeado ($CS)"; }

# close_sprint del MCP: una sola decisión se aplica a todas las tareas sin terminar
S3=$(call ana GET /boards/$BOARD/sprints | jget "[s['id'] for s in d if s['name']=='S3'][0]")
call ana POST /sprints/$S3/tasks "{\"taskIds\":[\"$TASK\"]}" >/dev/null
call ana POST /sprints/$S3/start '{"startDate":"2026-12-26","endDate":"2027-01-08"}' >/dev/null
call ana PATCH /organizations/$SP '{"mcpEnabled":true}' >/dev/null
TOKW=$(call ana POST /me/tokens "{\"name\":\"w\",\"organizationId\":\"$SP\",\"scopes\":[\"read\",\"write\"]}" | jget "d['token']")
OUT=$(curl -s -H "authorization: Bearer $TOKW" -H 'content-type: application/json' -X POST "$BASE/mcp" -d "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"tools/call\",\"params\":{\"name\":\"close_sprint\",\"arguments\":{\"sprintId\":\"$S3\",\"unfinished\":\"backlog\"}}}")
echo "$OUT" > /tmp/close_out.json
ERR=$(echo "$OUT" | jget "d['result']['isError']")
[ "$ERR" = "False" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: close_sprint del MCP debía cerrar con las pendientes al backlog"; }
call ana GET /boards/$BOARD/sprints | jget "[s['status'] for s in d if s['id']=='$S3'][0]" >/dev/null
ST=$(jget "[s['status'] for s in d if s['id']=='$S3'][0]" < "$TMP/body")
[ "$ST" = "CLOSED" ] && PASS=$((PASS+1)) || { FAIL=$((FAIL+1)); echo "FAIL: el sprint debía quedar cerrado ($ST)"; }
call ana PATCH /organizations/$SP '{"mcpEnabled":false}' >/dev/null

# --- Salir y propiedad ---
call ana DELETE /organizations/$SP/members/$ANA >/dev/null; expect "el propietario no puede salir sin transferir" 409
call ana PATCH /organizations/$SP/members/$BOB '{"role":"owner"}' >/dev/null; expect "transferir propiedad" 200
call ana DELETE /organizations/$SP >/dev/null; expect "ya sin ser propietaria no borra el espacio" 403

echo "----"; echo "pasaron $PASS, fallaron $FAIL"
[ "$FAIL" -eq 0 ]
