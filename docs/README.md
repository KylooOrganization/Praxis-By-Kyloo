# Documentación

Dos carpetas, con una regla que no se rompe: **no se mezclan**.

| Carpeta | Qué contiene | Se puede fiar de ella para… |
|---|---|---|
| [`system/`](system/) | Lo que **existe y se ha comprobado**, tal como está hoy | Entender el código real y trabajar encima |
| [`plans/`](plans/) | Lo que **se quiere hacer** y lo que está en marcha: alcance, objetivos, fases, decisiones | Saber hacia dónde va el proyecto |

## Reglas

1. **`system/` solo afirma lo que se ha verificado.** Cada hecho lleva cómo se comprobó (comando, prueba, medición) y en qué commit. Si no se ha comprobado, no está ahí: va a `plans/`.
2. **Un plan que se entrega se traslada.** Al cerrar una fase, lo construido se documenta en `system/` con su verificación, y el plan conserva solo la decisión y el registro (qué se hizo, qué trampas aparecieron).
3. **Si `system/` y el código discrepan, manda el código y se corrige el documento** en el mismo cambio. Un documento de `system/` desactualizado es un error, no una nota pendiente.
4. **Nada de `plans/` describe el presente.** Un lector que quiera saber «cómo funciona X hoy» solo mira `system/`.
5. Cada documento lleva arriba su fecha y el commit contra el que se verificó (en `system/`) o su estado (en `plans/`: *propuesto*, *en curso*, *entregado*, *descartado*).

Idioma: documentos, comentarios y commits en español; identificadores de código en inglés.
