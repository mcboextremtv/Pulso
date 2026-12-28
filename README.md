# Pulso

Reproductor de música libre, rápido y liviano. Sin telemetría, sin publicidad, sin WebView.

- **Núcleo en Rust** (`crates/core`): audio (symphonia vía rodio: MP3, FLAC, OGG, AAC/M4A, WAV), biblioteca SQLite con escaneo incremental, etiquetas (lofty) y letras sincronizadas (LRCLIB). No depende de la interfaz.
- **Interfaz en Slint** (`crates/app`) con renderizador por software: no necesita GPU, drivers ni runtimes externos. Un solo `.exe`.
- El audio abre el dispositivo solo al reproducir y corre en su propio hilo. La red solo se usa al pedir una letra.

## Entrega 1.12.2 (correcciones)
- **MusicBrainz:** el registro real mostró que las consultas se rechazan aunque se espere 16 minutos y que acierta a ciertas horas: es la saturación de su servidor de búsqueda, no el ritmo del usuario. Pulso reintenta solo (5 intentos, 3 s de pausa, avisando «reintentando 2 de 5») y, si todo falla, bloquea el botón 12, 22 o 32 s. El registro guarda la respuesta del rechazo (cabeceras y cuerpo) para diagnóstico.
- **Errores en castellano:** «out of bounds» al identificar por sonido.

## Entrega 1.12.1 (correcciones)
- **MusicBrainz:** el registro real mostró 24 de 32 búsquedas rechazadas aunque se esperaba lo que MusicBrainz pide (siempre `Retry-After: 1`). Ahora la espera mínima es de 10 s (+2 s de margen) y se duplica si vuelve a rechazar (hasta 2 min).
- **Doble clic:** el botón «Buscar por nombre» se bloquea mientras hay una búsqueda en curso.
- **Errores en castellano:** «failed to fill whole buffer» (archivo incompleto).

## Entrega 1.12.0
- **Árbol de carpetas como un explorador:** contraído al iniciar, con flecha para expandir o contraer cada carpeta con subcarpetas (clic en la flecha) y selección con clic en el nombre. Se recuerda la última carpeta abierta y solo se despliega su rama al iniciar (si ya no existe, vuelve a «Todas las canciones»). Al contraer una carpeta que contiene la seleccionada, la selección pasa a ella.

## Entrega 1.11.0
- **MusicBrainz:** al responder «saturado», el botón «Buscar por nombre» se bloquea con una cuenta regresiva (lo que MusicBrainz pida o 15 s, más 2 s de margen; se duplica si vuelve a rechazar, hasta 2 min). Ya no hay reintentos automáticos: MusicBrainz rechaza todo mientras se supera su límite, y reintentar lo alarga. La cuenta es global: sigue aunque se cierre el editor o se cambie de canción.
- **Editor de etiquetas:** botón «Mostrar en la carpeta» (abre el Explorador con el archivo seleccionado).

## Entrega 1.10.1 (correcciones)
- **«No admite ese tipo de etiqueta»:** ahora el mensaje indica el formato real del archivo (M4A/MP4, OGG…) y la extensión que le corresponde; el registro anota también qué hay tras la etiqueta ID3.
- **Renombrado:** plurales correctos en el resumen y sin guion sobrante al final del nombre.

## Entrega 1.10.0
- **Renombrar archivos de la carpeta abierta:** botón junto al engranaje (se activa en Ajustes → Renombrar archivos). Formato «Artista - Título.ext»; vista previa antes de aplicar; repetidos con «002», «003»…; nunca sobrescribe; renombra también la letra guardada; actualiza biblioteca y listas; registro `renombrados.txt` y «Deshacer el último lote». Solo archivos de esa carpeta (no subcarpetas); omite los que no tienen artista o título útiles y la canción que suena.
- **Audio:** el cambio del dispositivo predeterminado se detecta cada 0,5 s (antes 2 s), para acortar el silencio al conectar o desconectar audífonos.

## Entrega 1.9.3 (correcciones)
- **Audio resistente a cambios de dispositivo:** si se desconecta el Bluetooth, falla el dispositivo, el sonido deja de avanzar o Windows cambia el dispositivo predeterminado, Pulso reabre el audio y continúa en el mismo segundo; si no hay dispositivo, reintenta cada 1,5 s. Todo queda en el registro.
- **Abrir con Pulso:** reproduce el archivo que entrega Windows (esté o no en la biblioteca) y, con una ventana ya abierta, se lo pasa a ella.
- El módulo de renombrado (`rename.rs`: plan, sufijos 002, escalonado seguro, registro y deshacer) ya está con sus pruebas; el botón llega en el 1.10.0.

## Entrega 1.9.2 (mejoras pequeñas)
- **Buscar en la web con sitio a elegir** (letras): Google, Megalobiz, Genius, Musixmatch o Letras.com. La búsqueda se hace en Google limitada al sitio; la persona abre el resultado y pega la letra. Pulso no lee esas páginas.
- **Diagnóstico preciso de MP3 con relleno:** mide la etiqueta y los bytes de relleno hasta el audio (Pulso tolera 1024). Ayuda → Solución de problemas trae el comando de ffmpeg que lo arregla. No se añade reparación dentro de Pulso (modificaría los archivos).
- **Arranque:** el diagnóstico separa «preparar el dibujo» de «crear la ventana».
- **`.gitattributes`:** fin de línea uniforme (sin los avisos LF/CRLF de Git).

## Entrega 1.9.1 (correcciones)
- **Guardar etiquetas:** el mensaje ya no se contradice. Si el archivo empieza como el formato que dice su extensión, indica que la etiqueta o la cabecera están dañadas y cómo resolverlo; si es de otro formato, lo dice.
- **Archivos con problemas:** los archivos donde no se pueden guardar etiquetas entran también en `archivos-con-problemas.txt` y en *Acerca de* (antes solo quedaban en el registro).
- **Errores en castellano:** etiquetas, red y audio.
- **MusicBrainz:** reintenta (hasta 3 veces, respetando su tiempo de espera) cuando responde que está saturado, y la búsqueda por nombre limpia guiones sueltos.
- **Buscador:** el cursor queda centrado verticalmente.

## Entrega 1.9.0
- **Interfaz con botones cuadrados de esquinas redondeadas, del mismo tamaño y diseño en todas partes:** carpetas, listas, agrupar por artista, vista compacta, añadir todas, nueva lista/renombrar/eliminar, letra (buscar de nuevo, editar, eliminar), ajustes (engranaje) y ayuda («?»). Al pasar el ratón, su nombre aparece en la línea de estado. Logo y nombre junto a las pestañas.
- **Vista compacta** (manual, se recuerda): título y, debajo, artista, álbum y duración; el artista se omite si es el mismo en toda la lista o si está agrupado.
- **Buscar la letra de nuevo** sin pasar por el editor (pide confirmación si va a reemplazar una letra guardada).
- **Posición conservada:** las listas laterales (carpetas y listas) no pierden su sitio al alternar; la canción cuyo título se edita vuelve a la vista tras reordenarse.
- **Registro acotado durante toda la sesión:** 256 KB por archivo, dos como máximo (≈512 KB).

## Entrega 1.8.0 (nueva numeración X.C.D, ver `docs/versiones.md`)
- **Lista completa de archivos con problemas:** `archivos-con-problemas.txt` en la carpeta de datos, con la ruta de cada archivo y el motivo; se rehace en cada revisión. Antes solo se anotaban los 10 primeros de cada revisión en el registro, pese a que la ayuda decía lo contrario. Ahora el registro anota todos.
- **Motivos más precisos:** si el contenido no corresponde a la extensión (p. ej. un M4A guardado como `.mp3`), lo dice.
- **Guardar etiquetas:** si falla, el mensaje explica la causa probable y el registro anota el formato real y los primeros bytes del archivo.
- **Acerca de y diagnóstico** indica cuándo la revisión de la biblioteca está en curso.
- Los archivos con etiquetas ilegibles siguen sin aparecer en la biblioteca (decidido: evita riesgos de cuelgue).

## Hito 1.7: ayuda legible, restablecer ajustes y diagnóstico del arranque y de la actualización
- **Barra de desplazamiento propia, siempre visible**, en Ayuda, Ajustes y los resultados de identificación. Corregido un fallo por el que no se podía llegar al final de las páginas largas: el alto del texto que se ajusta al ancho se calculaba antes de ajustarlo y el recorrido quedaba corto.
- **Ajustes → Restablecer ajustes**, con advertencia: devuelve tamaños, orden, búfer de audio, aleatorio/repetir y posición de la ventana a sus valores iniciales. Conserva la clave de AcoustID y no toca la biblioteca, las listas ni las letras.
- **Ayuda** pasa al extremo derecho de la barra inferior, con **Ajustes** a su izquierda.
- **Archivos que no se pueden leer:** se anotan y no se reintentan mientras no cambien (antes se volvían a leer en cada actualización, lo que podía costar decenas de segundos). *Acerca de y diagnóstico* los lista con el motivo.
- **Escaneo:** ya no baja la prioridad de **disco** (solo la de procesador), que podía eternizarlo en un disco duro ocupado. Desglose de tiempos: recorrer carpetas frente a leer etiquetas.
- **Arranque:** la biblioteca se carga cuando la ventana ya está a la vista, y el diagnóstico separa *crear la ventana* de *mostrarla*.
- **Sugerencia de artista** cuando la etiqueta no sirve (vacía, solo números como «09», «<Desconocido>»): la primera carpeta debajo de tu carpeta de música, mostrada y avisada en el editor de etiquetas. La búsqueda automática de letras y la búsqueda por nombre ya no usan un artista inútil.
- El mensaje del editor de etiquetas ocupa su propia línea.

## Hito 1.6: velocidad, estabilidad, ayuda integrada y segunda opción de identificación
- **Ayuda dentro del programa** (botón *Ayuda*): páginas de uso, solución de problemas, créditos y licencias, y **Acerca de y diagnóstico** (versión, tiempo de arranque, de carga de la lista, última actualización de la biblioteca, búfer y cortes de audio, dónde están tus datos). Sin navegador: las páginas son los archivos de `docs/ayuda/`.
- **Búsqueda por nombre en MusicBrainz** como segunda opción cuando AcoustID no identifica una canción (botón *Buscar por nombre*). Sin clave; respeta el límite de una consulta por segundo y se presenta con nombre, versión y contacto, como pide MusicBrainz. Los resultados salen en dos líneas con álbum, año, porcentaje y método.
- **Identificación por sonido más robusta:** se comprueba la duración de la canción de varias formas y se reintenta con otra si hace falta; se distingue «AcoustID no la tiene» de «la conoce pero sin datos». Cada consulta queda en el registro.
- **Créditos** a AcoustID, MusicBrainz y LRCLIB en Ajustes, en el editor de etiquetas y en la ayuda; `THIRD-PARTY-LICENSES.txt` con las licencias de los 307 componentes incluidos.
- **Ventana:** recuerda posición, tamaño y si estaba maximizada; comprueba que se vea y que quepa en la pantalla (si no, se centra y se ajusta).
- **Registro de actividad** (`pulso.log`): qué encontró cada escaneo, qué archivos no pudo leer y por qué, errores inesperados. El escaneo avisa de los archivos con error y de cuánto tardó.
- **Estabilidad:** un fallo en un hilo ya no inutiliza la ventana; las recargas de la lista llegan siempre en orden; los ajustes se guardan de forma atómica; quitar una carpeta de la biblioteca pide confirmación.
- **Velocidad:** el escaneo lee la fecha de cada archivo del propio listado de la carpeta (en Windows ahorra una consulta al disco por archivo) y consulta lo ya conocido de una vez; no decodifica las carátulas incrustadas; corre con prioridad baja de CPU y de disco y espera un instante al abrir. Con 6000 archivos (Linux, disco rápido): primer escaneo 86 → 49 ms, reescaneo sin cambios 20 → 12 ms.
- Marca de agua del logo en el panel de letra cuando no hay letra.
- Acciones de GitHub actualizadas a las versiones con Node.js 24.

## Hito 1.5: carpetas recordadas, aleatorio/repetir e identificación
- **La biblioteca se actualiza sola:** Pulso recuerda tus carpetas de música y, al abrirse, busca en segundo plano canciones nuevas, borradas o editadas (solo relee lo que cambió). En *Ajustes → Biblioteca* se agregan y quitan carpetas, se actualiza a mano y se activa o desactiva la búsqueda al abrir. Una carpeta no disponible (disco desconectado) se salta sin borrar nada. El botón «Agregar carpeta» ya no está siempre en pantalla: aparece solo con la biblioteca vacía y en Ajustes.
- **Aleatorio y repetir** (nada, todo, una) junto a los controles; se recuerdan al reabrir.
- **Identificar canción** (lápiz de la fila → «Identificar canción»): calcula la huella de sonido (Chromaprint) y consulta AcoustID con tu clave de aplicación; eliges la coincidencia y se rellenan título, artista y álbum para guardarlos en el archivo.
- **Ajustes:** la clave de AcoustID se guarda sola al escribir o pegar y lo indica. Los campos de texto reciben el teclado al abrir los diálogos.
- Barras de progreso y volumen alineadas; los botones de control comparten línea central.
- Corregido: reescanear una carpeta podía quitar de la biblioteca las de nombre parecido (p. ej. «Música» y «Música Vieja»).
- `docs/firma-y-distribucion.md`: cómo publicar versiones y reducir los avisos de Windows. `LICENSE` (GPL-3.0) incluida.

## Hito 1.4: listas de reproducción, logo y clave de AcoustID
- **Listas tipo iTunes:** pestañas *Carpetas* / *Listas* en la barra lateral; tú eliges cómo navegar. En *Listas*: *Nueva lista*, *Renombrar*, *Eliminar* (no borra canciones). El botón **+** de cada fila abre «añadir a…» (lista existente o nueva); **Añadir todas a una lista** añade de una vez lo que estás viendo (una carpeta, o los resultados de una búsqueda). Dentro de una lista el botón es **−** (quitar de la lista). Las listas se enlazan por ruta de archivo: si un disco se desconecta y reaparece, sus canciones vuelven a la lista. No admiten canciones repetidas.
- **Logo e icono:** `assets/` trae `icon.svg`, `icon-*.png`, `icon.ico` y `favicon.ico`/`favicon.svg` (para la página del repositorio). El icono se incrusta en el `.exe` y se usa en la ventana.
- **Ajustes → AcoustID:** cuadro para la clave de *aplicación* (no la de usuario) y botón que abre https://acoustid.org/new-application. Por ahora solo se guarda; la identificación de canciones viene después.
- El desplazamiento al pasar de pista mueve la lista lo mínimo necesario.

## Hito 1.3: tabla, paneles ajustables y etiquetas
- **Paneles ajustables:** arrastra los divisores entre carpetas, canciones y letra; los tamaños se guardan (`%APPDATA%\Pulso\settings.txt`).
- **Tabla con columnas alineadas:** Título, Artista, Álbum y Duración. Clic en una cabecera ordena ascendente, otro clic descendente, un tercero vuelve al orden de carpeta. Arrastra el borde de una cabecera para cambiar su ancho.
- **Agrupar por artista** (botón sobre la tabla).
- **Editar etiquetas:** el lápiz de cada fila escribe título, artista y álbum dentro del archivo. Si es la canción que suena, se suelta un instante y se retoma en el mismo punto.
- **Lista que sigue a la canción:** al pasar a la siguiente pista (botón, o sola) la lista se desplaza hasta mostrarla; no se mueve si ya se ve ni mientras tú te desplazas.
- **Letra con líneas largas ajustadas al ancho** y desplazamiento automático a la línea activa.
- **Audio:** búfer de salida por defecto de 8192 tramas, cola de decodificación de 4 s y hilo de decodificación con prioridad algo mayor. En *Ajustes* puedes subir el búfer (Pequeño/Normal/Grande/Máximo); junto al botón aparece «cortes: N» si el decodificador no llegó a tiempo.

## Hito 1.2: carpetas y letras editables
- **Panel de carpetas** (izquierda): árbol real de tu disco con contadores; al elegir una carpeta se ven sus canciones y las de sus subcarpetas. «Todas las canciones» quita el filtro. La búsqueda funciona sobre la carpeta elegida.
- **Letras que tú controlas:** botones *Editar* y *Eliminar* sobre el panel de letra. En el editor puedes cambiar artista/título, pulsar *Buscar letra* (LRCLIB), *Buscar en la web* (abre tu navegador con la búsqueda; copias y pegas aquí), corregir el texto y *Guardar*. Con marcas `[mm:ss.xx]` se guarda como `.lrc` (sincronizada); sin marcas, como `.lyrics.txt`. Todo queda junto a la canción.
- Archivos sin etiquetas: el artista y el título se deducen del nombre (`017 - Artista - Título`); si no se puede, no se consulta la red y se avisa. Los errores de red ahora dicen la causa real.

## Hito 1.1: estabilidad del audio y del dibujo
- **Audio sin cortes:** un hilo aparte decodifica por adelantado y mantiene ~2 s de colchón; la tarjeta de sonido solo copia de ahí. El búfer de salida es de 4096 tramas (antes, el mínimo de Windows). Se prueba con `PULSO_AUDIO_BUFFER=<tramas>` (0 = el de Windows, 8192 = más margen).
- **Contador de cortes:** con `PULSO_BENCH=1` la consola imprime `cortes de audio acumulados: N` cuando el decodificador no llega a tiempo.
- **Dos modos de dibujo:** `PULSO_RENDERER=femtovg` (GPU, por defecto, con relanzamiento automático a software si la ventana no se puede crear) o `PULSO_RENDERER=software`. Probado en Windows 10: femtovg dibuja bien; software deja la ventana a medio pintar al restaurarla (no usar).
- Corregido: faltaban los códecs de `.wav` y `.ogg` (los MP3 funcionaban).

## Estado (hito 1)
Hecho: escanear carpetas, buscar, reproducir, pausa/anterior/siguiente, volumen, búsqueda en la barra de progreso (clic), letra sincronizada (se guarda como `.lrc` junto a la canción), paso automático a la siguiente pista.
Pendiente: MusicBrainz/AcoustID (completar etiquetas y carátulas), arrastrar en la barra de progreso, cola y listas, ecualizador, controles multimedia del sistema.

## Compilar en Windows 10 (equipo con 4 GB)
**Opción A, recomendada: no compilar en la laptop.** Sube el repo a GitHub; la pestaña *Actions* compila y publica `pulso.exe` como artefacto. Descárgalo y pruébalo.

**Opción B, compilar local:**
1. Instala *Build Tools for Visual Studio* con la carga "Desarrollo para el escritorio con C++" y luego `rustup-init.exe` (https://rustup.rs).
2. `cargo build --profile fast -p pulso -j 2`  (rápido, poca RAM, ejecutable en `target\fast\`)
3. Versión final: `cargo build --release -p pulso -j 2` (más lenta, binario más optimizado).

Prueba solo del audio y las letras, sin interfaz (compila en pocos minutos):
```
cargo run -p pulso-core --example play -- "C:\Musica\cancion.mp3"
```

## Medir la velocidad en la laptop
```
$env:PULSO_BENCH=1; .\pulso.exe     # imprime "ventana lista en X ms" (ejecútalo desde PowerShell)
```
Memoria: Administrador de tareas → pestaña Detalles → `pulso.exe` → Memoria (espacio de trabajo privado), en reposo y con una canción sonando.
Presupuesto: ventana en < 500 ms, sonido en < 1 s tras el doble clic, < 80 MB en reposo.

## Datos
Base de datos en `%APPDATA%\Pulso\library.db`. Los `.lrc` se guardan junto a cada canción.

## Licencia
GPL-3.0-or-later (por Slint). Añade el texto de la licencia como `LICENSE`.
