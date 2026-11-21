# Solución de problemas

## Dónde están mis datos

Todo está en la carpeta `%APPDATA%\Pulso` (en **Ayuda → Acerca de** hay un botón que la abre):

- `library.db`: la biblioteca y las listas.
- `settings.txt`: tus ajustes (tamaños, orden, clave de AcoustID…).
- `pulso.log`: el registro de actividad.

Borrar `settings.txt` devuelve los ajustes a sus valores iniciales. Tu música nunca se guarda aquí.

## El registro

`pulso.log` es un archivo de texto con lo que hizo Pulso: qué encontró cada escaneo, qué archivos no pudo leer y por qué, y cada consulta de identificación. Si algo falla, ábrelo con el Bloc de notas: casi siempre explica el motivo. Se renueva solo cuando crece demasiado.

## Una canción nueva no aparece

- Comprueba en **Ajustes → Biblioteca** que su carpeta está en la lista y sin el aviso «no disponible».
- Pulsa **Actualizar ahora**. El mensaje de estado indica cuántas canciones nuevas encontró y cuántas no pudo leer.
- Si el archivo aún se estaba copiando cuando Pulso lo revisó, vuelve a actualizar al terminar la copia.

## Cortes en el sonido

Sube el búfer en **Ajustes → Audio** (ver *Reproducción y audio*) y mira cuántos cortes cuenta.

## No encuentra la letra

Pulsa **Editar**, comprueba el artista y el título, y prueba **Buscar letra**. Si no hay, usa **Buscar en la web** y pega la que encuentres.

## La ventana quedó fuera de la pantalla

Pulso comprueba al abrir que la posición guardada sigue visible y, si no, centra la ventana. Si algo va mal, borra `settings.txt`.

## La identificación falla

Lee el mensaje del editor de etiquetas: indica si es la clave (¿es la de *aplicación*?), la conexión o que no hay coincidencias. Cada intento queda en el registro.
