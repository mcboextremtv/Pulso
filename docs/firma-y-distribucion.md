# Firma y distribución en Windows

Un `.exe` sin firma descargado de internet suele mostrar la pantalla azul de SmartScreen
(«Windows protegió su PC») y puede ser marcado por el antivirus. Firmarlo ayuda, pero **no lo
quita por sí solo y al instante**: SmartScreen también mira la reputación del archivo y del
firmante, y esa reputación se gana con descargas y tiempo.

## Qué hacer, en este orden

1. **Publicar versiones en GitHub Releases** (flujo `release.yml`): `git tag v0.5.0` y
   `git push origin v0.5.0`. Se publica el `.zip` con su `sha256.txt`, para que cualquiera pueda
   comprobar que el archivo es el original. Mantén siempre la misma dirección de descarga.
2. **Avisar a Microsoft si Defender lo marca por error** (falso positivo): portal de envío de
   Microsoft Security Intelligence, subiendo el `.exe`.
3. **Solicitar la firma gratuita de SignPath Foundation** (programa para código abierto):
   - licencia aprobada por OSI (Pulso es GPL-3.0-or-later: cumple) y repositorio público,
   - compilación automática desde el repositorio (ya la hace GitHub Actions),
   - una página o sección del proyecto con la política de firma y la frase
     «Free code signing provided by SignPath.io, certificate by SignPath Foundation»,
   - verificación en dos pasos en SignPath y en GitHub para todo el equipo,
   - aprobación de la Fundación: **no está garantizada**; hay proyectos pequeños rechazados por
     falta de usuarios. El certificado queda a nombre de SignPath Foundation, no del tuyo.
   Solicitud: https://signpath.org (sección «Apply»).
4. **Alternativas de pago:** certificados para desarrolladores de código abierto o individuales
   (p. ej. Certum, desde unos 49 €/año según proyectos que lo documentan; verifica el precio
   actual) o *Artifact Signing* de Microsoft (antes *Trusted Signing*), cuya disponibilidad para
   particulares depende del país: comprueba si el tuyo está incluido.
   Desde 2023 las claves de certificados públicos deben estar en hardware seguro, por lo que no
   existe ya un archivo `.pfx` suelto que se pueda guardar en GitHub: la firma se hace en la nube
   o con una llave USB.
5. **Mientras tanto**, a quien lo descargue: en la pantalla azul, «Más información» →
   «Ejecutar de todas formas».

## Qué no hacer

- No usar un certificado autofirmado para distribuir: no crea reputación y Windows lo trata como
  desconocido.
- No comprimir el `.exe` con empaquetadores (UPX y similares): aumentan los falsos positivos.
