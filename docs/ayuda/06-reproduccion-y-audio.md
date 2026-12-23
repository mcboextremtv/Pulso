# Reproducción y audio

## Aleatorio y repetir

- **Aleatorio:** reproduce las canciones de la lista actual en orden mezclado, cada una una sola vez por ciclo. **Anterior** vuelve a la pista que sonó antes.
- **Repetir** tiene tres estados: apagado, **todo** (al terminar la lista vuelve a empezar, volviendo a mezclar si el aleatorio está activo) y **una** (cuando termina una canción se repite esa; el botón *siguiente* sí avanza).
- Pulso recuerda ambos al reabrirlo. «La lista actual» es lo que estés viendo: una carpeta, una lista o los resultados de una búsqueda.

## Cómo suena sin cortes

Pulso decodifica la música por adelantado en un hilo aparte y guarda unos 4 segundos de audio listos. Si el equipo se atasca un instante (por ejemplo, al abrir otro programa), ese colchón lo absorbe y no se oye.

## Búfer de salida (Ajustes → Audio)

Si aun así oyes cortes, sube el tamaño del búfer: **Pequeño, Normal, Grande o Máximo**. Un búfer mayor aguanta mejor los tirones, pero la pausa y el volumen tardan un poco más en notarse. Se aplica desde la siguiente canción. El texto «cortes: N» junto a *Ajustes* cuenta las veces que el audio se quedó sin datos en esta sesión.

## Prioridades

La búsqueda de cambios en la biblioteca corre con prioridad algo menor de procesador (no la de disco, para que no se eternice en un disco duro ocupado), y el hilo que decodifica tiene prioridad algo mayor, para que la música tenga siempre preferencia.

## Cambiar de dispositivo o desconectar el Bluetooth

Si desconectas unos audífonos Bluetooth, o cambias el dispositivo de sonido de Windows, Pulso lo detecta y **vuelve a abrir el audio solo, siguiendo en el mismo punto de la canción**. Si no hay ningún dispositivo disponible, se queda en pausa con el aviso «Se perdió el dispositivo de audio; esperando uno nuevo…» y reanuda en cuanto aparezca uno. Cada incidente queda anotado en el registro de actividad.
