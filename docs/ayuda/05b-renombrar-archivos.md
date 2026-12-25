# Renombrar archivos

Pulso puede renombrar los archivos de una carpeta como **Artista - Título**, usando las etiquetas de cada canción. Solo actúa cuando tú lo pides, siempre te muestra antes lo que va a cambiar y se puede deshacer.

## Activar el botón

El botón no se ve hasta que lo actives: **Ajustes → Renombrar archivos → «Botón de renombrar: visible»**. Aparece en la barra inferior, a la izquierda del engranaje. Se puede volver a ocultar igual.

## Cómo se usa

1. En la lista de carpetas, abre la carpeta cuyos archivos quieres renombrar.
2. Pulsa el botón. Pulso muestra una vista previa: el nombre actual (en gris) y, debajo, el nombre nuevo.
3. Revisa la lista y pulsa **Aplicar cambios**. Si no te convence, **Cancelar** no cambia nada.

## Qué se renombra y qué no

- Solo los archivos de la carpeta abierta, no los de sus subcarpetas (abre cada subcarpeta por separado).
- Se omiten los archivos sin artista o sin título útiles en sus etiquetas, y la canción que está sonando. El resumen te dice cuántos y por qué.
- Los caracteres que Windows no admite en un nombre (\ / : * ? " < > |) se cambian por un guion.
- Si dos archivos darían el mismo nombre, el primero lo conserva y los demás llevan «002», «003»… al final, para que queden juntos y los veas. Si de verdad son distintos (en vivo, instrumental…), déjalos así; si son repetidos, puedes borrar uno.
- Pulso **nunca sobrescribe** un archivo: si el nombre ya está ocupado por otro, usa el siguiente número.
- La letra guardada junto a la canción se renombra con ella, y tu biblioteca y tus listas de reproducción se actualizan solas.

## Deshacer

Cada lote queda anotado en el archivo **renombrados.txt** de la carpeta de datos (nombre anterior → nombre nuevo). En el mismo diálogo, el botón **Deshacer el último lote** devuelve los nombres anteriores. Si un archivo no se puede renombrar (por ejemplo, está abierto en otro programa), se deja como estaba y se te avisa.
