# Documentación de Pulso

Estas mismas páginas se muestran dentro del programa, en **Ayuda** (abajo a la derecha), sin navegador.

## Ayuda de uso

1. [Primeros pasos](ayuda/01-primeros-pasos.md)
2. [Biblioteca y carpetas](ayuda/02-biblioteca-y-carpetas.md)
3. [Listas de reproducción](ayuda/03-listas-de-reproduccion.md)
4. [Letras](ayuda/04-letras.md)
5. [Etiquetas e identificación](ayuda/05-etiquetas-e-identificacion.md)
6. [Reproducción y audio](ayuda/06-reproduccion-y-audio.md)
7. [Solución de problemas](ayuda/07-solucion-de-problemas.md)
8. [Créditos y licencias](ayuda/08-creditos-y-licencias.md)

## Para quien publica o mantiene el proyecto

- [Firma y distribución en Windows](firma-y-distribucion.md)
- [Numeración de versiones y pendientes](versiones.md)
- `THIRD-PARTY-LICENSES.txt` (en la raíz): licencias completas de los componentes de terceros.
  Se regenera con `python3 tools/gen_licenses.py` cuando cambian las dependencias.
- `tools/gen_licenses.py` también regenera la página de créditos de la ayuda.

## Editar la ayuda

Las páginas son Markdown sencillo: títulos `#` y `##`, viñetas `-` y párrafos. Al compilar se incrustan en el programa.
No se admiten tablas ni imágenes.
