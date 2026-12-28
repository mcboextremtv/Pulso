# Numeración de versiones

Las versiones de Pulso tienen la forma **X.C.D**:

- **X**: cambios masivos o funciones muy importantes. Mientras el desarrollo no termine un punto importante se mantiene en **1**; no pasa a 2 todavía.
- **C**: se agregan funciones nuevas.
- **D**: correcciones, seguridad y mejoras pequeñas.

Ejemplos: pasar de 1.8.0 a 1.9.0 al agregar una función; de 1.8.0 a 1.8.1 al corregir un error.

La versión que muestra **Ayuda → Acerca de** es la misma que lleva el nombre del archivo de cada entrega (por ejemplo, `pulso-1.8.0.zip`).
Las versiones anteriores a la 1.8.0 mostraban 0.x.0, que correspondía a las entregas 1.x (la 0.7.0 era la entrega 1.7).

## Historial

- **1.12.2** (correcciones): «Buscar por nombre» reintenta solo hasta 5 veces con pausas de 3 s cuando MusicBrainz rechaza la consulta (su propio personal recomienda reintentar al ritmo normal: los 503 vienen de su límite global y de su servidor de búsqueda sobrecargado, no de la conexión del usuario) y solo si siguen rechazando bloquea el botón 12, 22 o 32 s con cuenta regresiva (antes llegaba a 82 s sin ayudar); el registro anota la respuesta completa del rechazo para diagnosticar; «out of bounds» en la identificación por sonido se traduce.
- **1.12.1** (correcciones): «Buscar por nombre» espera al menos 10 s (más 2 s de margen) tras un rechazo de MusicBrainz, porque su «Retry-After: 1» resultó insuficiente en la práctica, y queda bloqueado mientras hay una búsqueda en curso (un doble clic mandaba dos consultas a la vez); el error «failed to fill whole buffer» de archivos incompletos se traduce.
- **1.12.0**: el árbol de carpetas empieza **contraído** y tiene flechas para expandir y contraer cada carpeta con subcarpetas; Pulso recuerda la última carpeta abierta y al iniciar despliega solo la rama que lleva hasta ella.
- **1.11.0**: «Buscar por nombre» se bloquea con una cuenta regresiva cuando MusicBrainz responde que está saturado (espera lo que piden más 2 s, sin reintentos que alarguen el bloqueo; la cuenta sigue aunque se cierre el editor o se cambie de canción); botón «Mostrar en la carpeta» en el editor de etiquetas.
- **1.10.1** (correcciones): el mensaje «este formato no admite ese tipo de etiqueta» ahora dice qué formato real tiene el archivo y qué extensión le corresponde (un M4A guardado como «.mp3», por ejemplo); en el renombrado se corrigen los plurales del resumen y se quita el guion sobrante de títulos que terminan en «?» o similares.
- **1.10.0**: botón para **renombrar los archivos de la carpeta abierta** como «Artista - Título» (oculto por defecto; se activa en Ajustes), con vista previa, sufijos «002», «003»… para los repetidos, sin sobrescribir nunca, con su letra y sus listas actualizadas, y con registro (`renombrados.txt`) y opción de deshacer el último lote. El detector de cambio de dispositivo de audio comprueba cada medio segundo (antes cada 2 s).
- **1.9.3** (correcciones): al desconectar el Bluetooth o cambiar el dispositivo de sonido, Pulso reabre el audio solo y continúa en el mismo punto (antes dejaba de sonar hasta reiniciarlo); «Abrir con Pulso» ahora reproduce el archivo elegido y, si ya hay una ventana abierta, se lo pasa a esa en lugar de abrir otra; los fallos de audio quedan en el registro. Incluye el módulo de renombrado de archivos del 1.10.0 (todavía sin botón).
- **1.9.2** (mejoras pequeñas): «Buscar en la web» permite elegir el sitio (Google, Megalobiz, Genius, Musixmatch, Letras.com) y se recuerda; el mensaje al fallar guardar etiquetas indica cuántos bytes de relleno hay entre la etiqueta y el audio (el caso real de los MP3 con relleno) y la Ayuda trae el comando de ffmpeg que lo arregla; «Acerca de» separa «preparar el dibujo» de «crear la ventana»; `.gitattributes` para evitar los avisos de fin de línea (LF/CRLF) de Git en Windows.
- **1.9.1**: corrección del mensaje al fallar guardar etiquetas (decía «parece ser MP3» incluso cuando el archivo sí lo era; ahora indica que la etiqueta o la cabecera están dañadas); los archivos donde no se pueden guardar etiquetas entran en `archivos-con-problemas.txt` y en «Acerca de»; errores de etiquetas, red y audio en castellano; MusicBrainz reintenta solo cuando está saturado; cursor del buscador centrado.
- **1.9.0**: botones cuadrados con iconos del mismo diseño en toda la interfaz (carpetas, listas, agrupar, vista compacta, añadir todas, letra, ajustes y ayuda) con su nombre al pasar el ratón; logo y nombre junto a las pestañas; vista compacta manual; botón para buscar la letra de nuevo sin entrar al editor; las listas laterales conservan su posición y la canción editada vuelve a la vista tras reordenarse; el registro se limita durante toda la sesión (256 KB, dos archivos como máximo).
- **1.8.0**: mensaje claro al fallar guardar etiquetas (con el formato real del archivo en el registro); lista completa de archivos con problemas en `archivos-con-problemas.txt` y todos los fallos en el registro; motivos más precisos para contenedores mal identificados; «Acerca de» indica cuándo la revisión está en curso; nueva numeración.

## Pendiente

- **1.10.0**: renombrar archivos con el nombre ya corregido.
- Decidido no hacer: mostrar en la biblioteca los archivos con etiquetas ilegibles (podría provocar cuelgues); se reevaluará más adelante.
