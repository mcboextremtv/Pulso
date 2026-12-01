# Numeración de versiones

Las versiones de Pulso tienen la forma **X.C.D**:

- **X**: cambios masivos o funciones muy importantes. Mientras el desarrollo no termine un punto importante se mantiene en **1**; no pasa a 2 todavía.
- **C**: se agregan funciones nuevas.
- **D**: correcciones, seguridad y mejoras pequeñas.

Ejemplos: pasar de 1.8.0 a 1.9.0 al agregar una función; de 1.8.0 a 1.8.1 al corregir un error.

La versión que muestra **Ayuda → Acerca de** es la misma que lleva el nombre del archivo de cada entrega (por ejemplo, `pulso-1.8.0.zip`).
Las versiones anteriores a la 1.8.0 mostraban 0.x.0, que correspondía a las entregas 1.x (la 0.7.0 era la entrega 1.7).

## Historial

- **1.8.0**: mensaje claro al fallar guardar etiquetas (con el formato real del archivo en el registro); lista completa de archivos con problemas en `archivos-con-problemas.txt` y todos los fallos en el registro; motivos más precisos para contenedores mal identificados; «Acerca de» indica cuándo la revisión está en curso; nueva numeración.

## Pendiente

- **1.9.0**: botones de icono (agrupar por artista, vista compacta, Carpetas y Listas) con el logo y el nombre en la barra lateral, y vista compacta manual.
- **1.10.0**: renombrar archivos con el nombre ya corregido.
- Decidido no hacer: mostrar en la biblioteca los archivos con etiquetas ilegibles (podría provocar cuelgues); se reevaluará más adelante.
