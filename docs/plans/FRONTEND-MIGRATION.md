# Migración del frontend original

El frontend de Praxis es **el Next original** (mismo diseño, mismas pantallas), movido a `web/` como **un solo
proyecto**. Lo que cambia es de dónde saca los datos: ya no habla con el gateway de NestJS sino con la API de Rust.

## Decisiones

- **Un solo origen.** Next reenvía `/api/*` a Rust (`rewrites()` en `next.config.ts`, variable `API_URL`). La cookie
  de sesión es de primera parte y el flujo OIDC vuelve al origen de Next (`PUBLIC_URL` de Rust = origen de Next).
- **Sesión opaca, sin JWT.** Rust guarda la sesión (`sessions`) y pone la cookie `praxis_session`. El frontend solo
  comprueba que exista (`src/proxy.ts`) y la valida con `GET /api/me` (`commons/auth/session.ts`). Una cookie muerta
  pasa por `/auth/expired`, que la borra y manda al login.
- **Sin contraseñas.** Se entra con Kyloo o Google (`/api/auth/{provider}/start`); `dev-login` solo en desarrollo.
- **Respuestas sin sobre.** La API devuelve el recurso a pelo y los errores como `{ error: { code, message } }`
  (`commons/api/envelope.ts`).
- **No se replica el contrato legacy.** Lo que arrastraba deuda (`credentialId`, roles globales, planes, roles de
  proyecto como diccionario) se descarta. Cuando una pantalla necesita una forma, la API la sirve con la forma más
  limpia que esa pantalla pueda leer, y si no, se cambia la pantalla.
- **Vocabulario:** `organization` (no «space») en código. La copia visible sigue diciendo «Organización».
- **Fuera:** PRAX, facturación y cuotas, análisis, reglas de automatización, edición simultánea de documentos.

## Estado por pantalla (2026-12-12)

| Pantalla | Estado |
|---|---|
| Login, sesión, guard | hecho |
| Armazón (barra, perfil, presencia, selector de organización) | hecho |
| Proyectos, proyecto, tablero, tarea, campos personalizados | hecho y comprobado en navegador |
| Sprints, backlog, burndown | adaptado; falta ver el burndown con Scrum activo |
| Documentos (sin edición simultánea) | hecho y comprobado: guardado automático, conflicto, historial, compartir |
| Chat de proyecto y privado, avisos en vivo | adaptado y cubierto por `test-api.sh`; falta recorrido visual de adjuntos, hilos y chat privado |
| Invitaciones, equipo, organización | adaptado; falta recorrido visual |
| Integraciones (MCP) | adaptado |
| Administración (cuentas y organizaciones) | hecho y comprobado |
| Limpieza de PRAX, facturación, reglas, collab | hecha en código y en ayuda/landing; **quedan los textos legales** (términos y privacidad mencionan Stripe, PRAX y planes) |
