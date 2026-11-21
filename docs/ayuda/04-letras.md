# Letras

## Cómo se buscan

- Al reproducir una canción, Pulso busca primero una letra guardada junto al archivo.
- Si no hay y la canción tiene artista y título (en sus etiquetas, o deducibles del nombre del archivo, como «Artista - Título»), consulta **LRCLIB** (lrclib.net), un servicio abierto con letras sincronizadas, y guarda el resultado junto a la canción.
- Con letra sincronizada, la línea activa se resalta y la vista se desplaza sola.

## Dónde se guardan

- `cancion.lrc` (con marcas de tiempo `[mm:ss.xx]`): letra sincronizada.
- `cancion.lyrics.txt`: letra sin sincronizar.

Ambos se guardan junto al archivo de música.

## Editarla tú

El botón **Editar** del panel de letra abre un editor:

- Cambia el artista o el título y pulsa **Buscar letra** para consultar LRCLIB de nuevo.
- **Buscar en la web** abre tu navegador con la búsqueda; copia la letra y pégala en el editor.
- Corrige el texto y pulsa **Guardar**. Si el texto trae marcas `[mm:ss.xx]`, se sincroniza.
- **Eliminar** borra la letra guardada.

Muchas letras de internet traen errores o tiempos desajustados: por eso el editor es tuyo.
