# Solución de problemas

## Dónde están mis datos

Todo está en la carpeta `%APPDATA%\Pulso` (en **Ayuda → Acerca de** hay un botón que la abre):

- `library.db`: la biblioteca y las listas.
- `settings.txt`: tus ajustes (tamaños, orden, clave de AcoustID…).
- `pulso.log`: el registro de actividad.
- `archivos-con-problemas.txt`: la lista completa de archivos que Pulso no pudo leer o en los que no pudo guardar etiquetas, con su ruta y el motivo. Se rehace en cada revisión de la biblioteca.

Para volver a los ajustes iniciales usa **Ajustes → Restablecer ajustes**: pide confirmación y no toca tu biblioteca, tus listas, tus letras ni tu clave de AcoustID. Tu música nunca se guarda aquí.

## El registro

`pulso.log` es un archivo de texto con lo que hizo Pulso: qué encontró cada escaneo, qué archivos no pudo leer y por qué, y cada consulta de identificación. Si algo falla, ábrelo con el Bloc de notas: casi siempre explica el motivo. No crece sin límite: al llegar a 256 KB se guarda como `pulso.old.log` (sustituyendo a la copia anterior) y empieza uno nuevo, así que entre los dos ocupan como máximo unos 512 KB. No caduca por tiempo.

## Hay archivos que Pulso no puede leer

Mira **archivos-con-problemas.txt** en la carpeta de datos. El motivo es el mensaje de la biblioteca de etiquetas y a veces no es exacto, pero la ruta sí lo es. Pulso añade una pista cuando el contenido no corresponde a la extensión (por ejemplo, «el contenido parece ser M4A pero la extensión es .mp3»). Los casos más comunes son archivos con la extensión equivocada, con etiquetas dañadas (suele arreglarse quitándoselas con otro programa) o incompletos. Todos los motivos están en castellano; si alguno no lo estuviera, lleva entre paréntesis el detalle técnico original.

## MusicBrainz «está saturado» o «rechazó las consultas»

La búsqueda por nombre usa el servidor de búsqueda de MusicBrainz, que últimamente está **sobrecargado de su lado** (ellos mismos lo han reconocido, sobre todo por el tráfico de robots) y rechaza parte de las consultas con el error 503, aunque tú no hagas muchas. Su recomendación es seguir reintentando con calma, y eso hace Pulso: reintenta solo hasta 5 veces con pausas de 3 s, mostrando «reintentando (2 de 5)…». Si aun así siguen rechazando, bloquea el botón unos segundos con una cuenta regresiva (10, 20 y como máximo 30 s, más 2 s de margen) para no insistir en vano; la cuenta sigue aunque cierres el editor o cambies de canción, y el botón también queda bloqueado mientras hay una búsqueda en curso. Si falla mucho, prueba en otro momento del día: suele funcionar mejor de madrugada (hora de Europa). La identificación por sonido usa otro servicio y no se ve afectada.

## «Este formato no admite este tipo de etiqueta»

Pulso escribe las etiquetas como ID3, que no se pueden guardar en archivos M4A/MP4 ni OGG/Opus. Si un archivo se llama «.mp3» pero por dentro es de otro de esos formatos, el mensaje lo dice («su audio es M4A/MP4») y te indica la extensión correcta. Se arregla cambiándole la extensión (por ejemplo, de .mp3 a .m4a) y volviendo a editarlo. El archivo se puede reproducir igual mientras tanto.

## Un MP3 con relleno entre la etiqueta y el audio

Si al guardar etiquetas Pulso dice que hay «N bytes de relleno» entre la etiqueta y el audio, el archivo suena bien pero su estructura no es limpia: en algún momento la etiqueta se redujo y quedó el sobrante. Pulso solo admite hasta 1024 bytes de relleno. Se arregla copiando el audio a un archivo nuevo, sin recodificarlo, con ffmpeg (un programa aparte, ffmpeg.org):

ffmpeg -i "archivo.mp3" -c:a copy -id3v2_version 3 -write_id3v1 0 "archivo_limpio.mp3"

Comprueba que el archivo nuevo suena bien y dura lo mismo antes de reemplazar el original; después Pulso podrá guardar etiquetas en él. Pulso no hace esta reparación por sí mismo, porque modificaría tus archivos.

## Una canción nueva no aparece

- Comprueba en **Ajustes → Biblioteca** que su carpeta está en la lista y sin el aviso «no disponible».
- Pulsa **Actualizar ahora**. El mensaje de estado indica cuántas canciones nuevas encontró y cuántas no pudo leer.
- Si el archivo aún se estaba copiando cuando Pulso lo revisó, vuelve a actualizar al terminar la copia.

## Pulso tarda en abrir o en actualizar la biblioteca

Abre **Ayuda → Acerca de y diagnóstico**: muestra cuánto tardó la ventana en estar lista (y en qué fases), cuánto tardó la última actualización de la biblioteca y su desglose (recorrer las carpetas frente a leer etiquetas), y los archivos que no se pueden leer. Con esos datos se ve dónde se va el tiempo. Si hay muchos archivos ilegibles, revisa el motivo en el registro: suelen ser archivos dañados o que no son audio.

## Cortes en el sonido

Sube el búfer en **Ajustes → Audio** (ver *Reproducción y audio*) y mira cuántos cortes cuenta.

## No encuentra la letra

Pulsa **Editar**, comprueba el artista y el título, y prueba **Buscar letra**. Si no hay, usa **Buscar en la web** y pega la que encuentres.

## La ventana quedó fuera de la pantalla

Pulso comprueba al abrir que la posición guardada sigue visible y, si no, centra la ventana. Si algo va mal, usa **Ajustes → Restablecer ajustes**.

## La identificación falla

Lee el mensaje del editor de etiquetas: indica si es la clave (¿es la de *aplicación*?), la conexión o que no hay coincidencias. Cada intento queda en el registro.
