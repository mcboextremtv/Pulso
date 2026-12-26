# Etiquetas e identificación

## Editar etiquetas

El lápiz de cada fila abre el editor de **título, artista y álbum**. **Guardar en el archivo** escribe los cambios dentro del archivo de música. Si es la canción que suena, se detiene un instante para soltar el archivo y se retoma en el mismo punto.

Si el artista de la etiqueta no sirve (está vacío, son solo números como «09» o dice «<Desconocido>»), Pulso sugiere el nombre de la carpeta del artista, a la vista y avisándote, para que lo revises antes de guardar. Nunca se guarda nada sin que pulses **Guardar en el archivo**.

Si no se pueden guardar los cambios, el mensaje explica la causa. Hay dos casos frecuentes: un archivo cuya extensión no corresponde a su contenido (por ejemplo, un M4A guardado como «.mp3») o un archivo que sí empieza como un MP3 pero cuya etiqueta o cabecera está dañada. En ambos se puede reproducir, pero no escribir etiquetas en él; la solución suele ser quitarle las etiquetas con otro programa y volver a editarlas aquí. El botón **Mostrar en la carpeta** del editor abre el Explorador con ese archivo ya seleccionado, para que puedas corregirlo (por ejemplo, cambiarle la extensión). Ese archivo queda anotado en la lista de archivos con problemas, y en el registro Pulso anota lo que encontró dentro.

## Identificar una canción

Hay dos formas, y ambas solo se usan cuando tú lo pides:

- **Identificar por sonido:** calcula la huella de la canción y la consulta en **AcoustID**. Necesita una clave de aplicación gratuita (ver abajo). Es la mejor opción cuando el archivo no tiene datos fiables.
- **Buscar por nombre:** busca en **MusicBrainz** con el título y el artista que ves en el editor (puedes corregirlos antes). No necesita clave. Úsala cuando el sonido no dé resultados.

Cada coincidencia muestra el artista y el título, y debajo el álbum, el año, el porcentaje de acierto y el método. Elige la que corresponda: los datos pasan a los campos y **tú decides si guardas**.

## La clave de AcoustID

1. En **Ajustes → Identificación**, pulsa **Obtener clave**: se abre la página de registro de AcoustID (acoustid.org/new-application).
2. Registra tu aplicación y copia la **clave de aplicación** (no la «clave de usuario» que se ve al iniciar sesión).
3. Pégala en el cuadro. Se guarda sola; no hay que pulsar nada.

## Por qué a veces no la reconoce

- AcoustID se alimenta entre todos sus usuarios: si nadie ha enviado esa versión concreta de la canción (una edición regional, una regrabación), no la tiene.
- A veces conoce la grabación pero aún sin datos (título y artista). Pulso lo indica; prueba entonces **Buscar por nombre**.
- Para la consulta se usan la huella de los primeros dos minutos y la duración de la canción. Pulso comprueba la duración de varias formas y reintenta con otra si hace falta.

Cada consulta queda anotada en el registro, con la duración enviada y cuántas coincidencias hubo.
