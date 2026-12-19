# Reparación de portadas — compatibilidad de rutas

## Estado verificado

Corrección publicada en `https://librelula.vercel.app`, despliegue `dpl_CBFyK8zwEsYET5TaXyK3Aajqiif1` (`https://libr-lula-nh2yxuml7-ghospi.vercel.app`). La inspección posterior de Vercel confirmó Ready, production y el alias canónico. El equipo continúa en Hobby; no se modificaron planes ni se crearon servicios.

La revisión paginada actual devolvió **1030 fichas**, ninguna con `cover` vacía. Esto no demuestra por sí solo que todos los enlaces externos funcionen: la auditoría completa de descargas/decodificación continúa por separado.

## Problema confirmado y reparación

Tres fichas guardan rutas `/librelula/images/covers/...`, mientras los archivos públicos están en `/images/covers/...`:

- `manual_f91e6273c2c25f16`: Una Corte de Rosas y espinas (ACOTAR, #1).
- `manual_29f8fd1065575171`: La guía del mago frugal para sobrevivir en la Inglaterra del Medievo.
- `manual_718902b5690eff2f`: Trenza del mar Esmeralda (Novela Secreta, #1).

Se añadió una reescritura interna limitada a `/librelula/images/covers/:path*` → `/images/covers/:path*`. No se cambian IDs, valores en base de datos, reseñas, bibliotecas, progreso de lectura ni imágenes originales. Las URLs externas no se modifican. Se conserva la configuración de entrada PHP.

Después del despliegue se descargaron y decodificaron las tres portadas desde ambas rutas. Todos los pares devolvieron HTTP 200, image/jpeg y SHA-256 idéntico. ACOTAR también se comprobó con query string. Se revisó visualmente la identidad de las portadas: ACOTAR, Mago frugal y Trenza. Trenza conserva la resolución anterior 229×350; esta intervención repara su carga, no mejora la definición.

## Preservación y pruebas

- Dos pruebas específicas: fallo observado antes de añadir la regla; ambas pasan después.
- Suite frontend: **128 pruebas aprobadas**, cero fallos.
- `git diff --check`: correcto.
- Se verificaron los **68 archivos públicos** del despliegue anterior contra sus huellas antes de preparar el paquete, y nuevamente contra producción después de publicarlo. Todos coinciden; no se recompiló ni sustituyó la interfaz.
- El único cambio del paquete publicado es la regla de routing. No hay migraciones ni escrituras de base de datos.

## Evidencia y recuperación

- `frontend/tests/legacyCoverRoutes.test.js`.
- `vercel.json`: compatibilidad preservada para futuros builds de fuente.
- `rust/.local/cover-routes-release-v1/`: paquete prebuilt publicado.
- `rust/.local/cover-routes-release-v1-manifest.json`: preservación previa y configuración.
- `rust/.local/cover-routes-production-verification.json`: comprobaciones HTTP, tamaños y huellas posteriores.
- `rust/.local/prepare-cover-route-release.py` y `verify-cover-route-release.py`: procedimientos ejecutados.
- Despliegue previo para recuperación: `dpl_8kkfEr1ytAmEpUPHwBMDkZnDsvtM`; su paquete original se conservó intacto.

No se hizo commit ni push. La corrección de fuente sigue en el checkout local; un despliegue futuro desde una rama que no la incluya podría perderla. La regla publicada corresponde al host Vercel, no prueba que el servidor Rust local acepte esas mismas rutas antiguas.

## Pendiente antes de declarar «todas reparadas»

Recibir y verificar la auditoría completa de imágenes externas; distinguir imágenes realmente ausentes/incorrectas de bloqueos HTTP, problemas temporales y miniaturas pequeñas. No contar un URL no vacío o una respuesta HTTP 200 HTML como portada válida. No se han sustituido imágenes por placeholders.
