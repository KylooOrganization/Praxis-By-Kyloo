# Trampas y decisiones

1. **Los nombres de tablero y columnas por defecto se guardan en el idioma de quien crea el proyecto.** Son datos
   del usuario, no pasan por el catálogo de textos; el único momento de acertar es la creación
   (`projects::default_names`).
2. **Un 404 en vez de un 403** para lo que el usuario no puede ver: no se revela que existe.
3. **El `ValidationPipe` no existe aquí**: cada ruta valida a mano su cuerpo y responde `VALIDATION_FAILED`.
4. **`.env` no se puede hacer `source`** si tiene valores con `<…>` sin comillas; se exportan solo las variables
   necesarias (ver el README).
5. **Un `Date` viaja como cadena RFC 3339**; el cliente nunca asume otra forma.
6. **Las plurales de la interfaz** usan la clave `.one` cuando `n === 1` (`organization.projects.one`).
7. **Transiciones CSS y capturas**: una captura inmediata tras cambiar de tema puede mostrar colores a medias.
