# Biblioteca y carpetas

## Formatos que reproduce

MP3, FLAC, OGG (Vorbis), AAC y M4A, ALAC (M4A sin pérdida) y WAV. Pulso incluye sus propios decodificadores libres (Symphonia): no depende de los códecs del sistema.

## Cómo se mantiene al día

- Al abrir Pulso, y mientras lo usas, busca cambios en segundo plano con prioridad baja para no interferir con la música. Solo vuelve a leer lo que cambió, por eso es rápido.
- **Ajustes → Biblioteca → Actualizar ahora** lo hace al momento. El interruptor **Buscar cambios al abrir** lo activa o desactiva.
- Si una carpeta no está disponible (por ejemplo, un disco externo desconectado), Pulso la salta y **no borra nada**: cuando vuelva, todo seguirá en su sitio.
- Si algún archivo no se puede leer, el mensaje de estado lo avisa y queda anotado con su ruta y el motivo (ver *Archivos que no se pueden leer*, más abajo).

## Archivos que no se pueden leer

Si un archivo no se puede leer (está dañado, está incompleto o en realidad no es audio), Pulso lo anota y **no lo vuelve a intentar mientras no cambie**, para no perder tiempo en cada actualización. Los primeros aparecen, con el motivo, en **Ayuda → Acerca de y diagnóstico**, y la lista completa, con la ruta de cada archivo, en el archivo **archivos-con-problemas.txt** de la carpeta de datos (el botón *Abrir carpeta de datos* la abre). Ese archivo se rehace en cada revisión, así que siempre está al día. Si lo reemplazas o lo arreglas, Pulso lo detecta solo.

## Quitar una carpeta

**Ajustes → Biblioteca → Quitar** saca la carpeta y sus canciones de la biblioteca. **Tus archivos no se tocan.** Las listas conservan sus canciones y estas reaparecen si vuelves a agregar la carpeta.

## El árbol de carpetas

La pestaña **Carpetas** muestra el árbol real de tu disco con el número de canciones de cada carpeta (incluidas las de sus subcarpetas). Elegir una carpeta filtra la lista; **Todas las canciones** quita el filtro.


## El árbol de carpetas

Al abrir Pulso, el árbol aparece **contraído**: solo el primer nivel. Las carpetas con subcarpetas llevan una **flecha**: pulsa la flecha para expandir o contraer, y pulsa el nombre para ver sus canciones. Pulso recuerda la **última carpeta que tenías abierta** y, al iniciar, despliega solo la rama que lleva hasta ella. Si contraes una carpeta que contiene la que estás viendo, la selección pasa a esa carpeta, como en el Explorador de Windows.
