# Librélula — migración paralela a Rust

## Alcance confirmado

- Mantener la aplicación web y desarrollar la versión Rust en paralelo.
- Objetivo de alojamiento: 0 €/mes, condicionado a cuotas gratuitas y disponibilidad de los proveedores. No habilitar servicios de pago ni sobreconsumo facturable.
- Conservar catálogo, fichas, portadas, cuentas, biblioteca personal, estados de lectura y reseñas.
- Mejorar la interfaz sin perder funciones existentes dentro del alcance.
- Excluir de la nueva versión la subida, almacenamiento y lectura de PDF/EPUB. No eliminar archivos ni registros existentes como parte de esta decisión.
- No reemplazar la web publicada hasta probar la alternativa. No hacer commits ni pushes sin solicitud.

## Evidencia del punto de partida

Repositorio local: `C:/Users/sofia/librelula`.
Remoto: `https://github.com/sofiaromor/librelula`.
Revisión local y main remoto consultados: `8689384dfb519fab42c8cb4af9a7641c33331748`.
El árbol de trabajo estaba limpio antes de crear este documento.

- `frontend/src/lib/catalogApi.js` consulta las funciones RPC `catalog_books_page` y `catalog_filter_options` de Supabase; no asumir que el PHP histórico sea el backend activo de todas las pantallas.
- `frontend/src/lib/supabase.js` configura autenticación de Supabase mediante variables de entorno. No se han leído archivos de credenciales.
- `supabase/catalog-pagination.sql` define búsqueda, filtros, ordenación y paginación con seguridad del invocador. Incluye campos PDF/EPUB que no deben exponerse en el contrato de la nueva aplicación.
- Hay funciones sociales, clubes, notificaciones, colecciones y visuales de libros en el repositorio. Requieren inventario y pruebas de paridad antes de afirmar una migración completa.
- No se han consultado datos de usuarios ni medido el uso real de la base de datos o Storage.

## Arquitectura propuesta, pendiente de pruebas

- Frontend Rust con Leptos y compilación WebAssembly para alojamiento estático.
- API Rust con Axum.
- Conservar inicialmente Supabase para datos y autenticación, respetando RLS. No introducir una clave service_role en el navegador ni usarla para eludir permisos.
- Un contrato explícito para fichas bibliográficas sin campos ni rutas de documentos PDF/EPUB.
- CSS y recursos existentes reutilizables tras revisión; Rust no elimina HTML/CSS ni garantiza ausencia total de JavaScript de integración.

## Secuencia de implementación

1. Preparar compilador Rust, herramientas de enlace de Windows y target WebAssembly; comprobar compilación y ejecución reales.
2. Crear un directorio aislado `rust/` sin modificar el build ni despliegue actual.
3. Implementar una primera ruta vertical: API y catálogo paginado con búsqueda, estados de carga/error y pruebas. Verificarla con datos autorizados, sin presentar fixtures como datos de producción.
4. Incorporar autenticación y biblioteca personal, estados, reseñas y controles de acceso con pruebas de aislamiento entre usuarios.
5. Revisar paridad de funciones sociales, colecciones, clubes y presentación de libros; acordar cualquier exclusión adicional.
6. Preparar configuración de despliegue gratuito, respaldos y procedimiento de recuperación. Confirmar planes, cuotas y acceso antes de crear servicios.
7. Publicar una URL de pruebas independiente; validar móvil, escritorio, permisos y consumo antes de cualquier sustitución de la web actual.

## Condiciones del alojamiento consideradas

Fuentes consultadas:
- https://render.com/docs/free
- https://supabase.com/pricing
- https://developers.cloudflare.com/pages/platform/limits/

Render Free tiene disco efímero y suspensión por inactividad: nunca almacenar allí la única copia de datos. Su PostgreSQL gratuito caduca a los 30 días y no se propone para persistencia de Librélula.
Supabase Free publica cuotas de 500 MB de base de datos y 1 GB de archivos, además de transferencia limitada y posible pausa por inactividad. Son condiciones del proveedor, no una medición de esta cuenta ni garantía futura.
Cloudflare Pages es candidato para el frontend estático; no equivale a alojar un proceso Axum nativo.
Las portadas también consumen almacenamiento o transferencia. Excluir PDF/EPUB reduce el consumo pero no demuestra que todos los datos quepan.
No se han creado servicios ni conectado nuevas cuentas.

## Entorno de desarrollo verificado

- Rustup se ha instalado mediante el paquete oficial `Rustlang.Rustup` de Winget. Se verificaron `rustc 1.100.1`, `cargo 1.100.1` y el toolchain activo `stable-x86_64-pc-windows-msvc`. Sus ejecutables están en `C:/Users/sofia/.cargo/bin/`; no asumir que las sesiones ya abiertas tengan el PATH actualizado.
- Después de la intervención de la usuaria, `vswhere` detecta `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` en `C:\Program Files\Microsoft Visual Studio\18\Community`.
- Docker CLI existe, pero el motor Linux no responde; no hay una vía de compilación por contenedor disponible actualmente.
- Winget identifica el instalador oficial `Rustlang.Rustup`.

La usuaria autorizó instalar las herramientas y pidió explicaciones durante el proceso para aprender: explicar brevemente objetivo, cambio y verificación antes de cada fase, mostrando resultados reales y distinguiendo instalación de prueba funcional.

Los intentos iniciales fallaron por falta de elevación y porque el instalador no reconoció la ruta pasada con barras `/`. El mensaje de cancelación no demostró una acción de la usuaria. La vía visible `Modificar` permitió seleccionar la carga C++; la usuaria confirmó después haber completado el paso. No se eludió UAC.

Verificación real: se compiló y ejecutó un programa de comprobación fuera del repositorio, y su ejecutable de pruebas terminó con `2 passed; 0 failed`. Comprueba una ida y vuelta UTF-8 y lectura real del directorio de trabajo; no son pruebas de funcionalidades de Librélula. Se instaló el target `wasm32-unknown-unknown` y se compiló también un archivo WebAssembly cuya cabecera se verificó. El módulo WebAssembly aún no se ha ejecutado en navegador. El programa y sus binarios están en el scratch del perfil bajo el nombre `librelula-rust-toolchain-check`; son comprobaciones del entorno, no código de aplicación.

## Estado

**Preview nativa ya desplegada:** `dpl_HfJV7A9ceJQGYfgzFQjJZyyYTkfp`, Ready, en `https://libr-lula-rhvq52c3r-ghospi.vercel.app`, proyecto Hobby existente. API con 28/28 consultas coincidentes, 980 libros e igualdad de filtros; 67 assets idénticos y HTML original más el único script observado de la barra Preview de Vercel. Pasan 20 pruebas Rust, 126 frontend y 1 de empaquetado. Producción canónica permanece en la release de perfiles. La Preview exige acceso Vercel; revisión visual alojada y promoción pendientes. Detalles de seguridad, pruebas y evidencia en `docs/RUST_VERCEL_PREVIEW.md`.

**Avance más reciente:** el catálogo original completo se consulta ahora a través de `GET /api/catalog/books` en el build local opt-in `VITE_RUST_CATALOG_BOOKS=true`, conservando los 22 campos de la RPC y las referencias a documentos, sin retirar lectores. Se compararon 28 consultas reales y todos los 980 libros aprobados, en 17 páginas de hasta 60 registros, sin IDs duplicados ni diferencias de metadatos. Pasan 18 pruebas Rust y 126 frontend, con Clippy, formato, build y ESLint correctos. Navegador autenticado: catálogo, página 2, búsqueda Circe y ficha. Producción Rust aún pendiente; la web publicada conserva la release de perfiles. Contrato, evidencia, límites y reproducción en `docs/RUST_CATALOG_CONTRACT.md`. Los párrafos siguientes documentan etapas anteriores y sus recuentos en ese momento.

Preparación, inventario y comprobación del compilador realizados. Existe una primera implementación independiente en `rust/`: Axum, Leptos SSR, búsqueda y paginación de solo lectura, contrato sin campos de documentos, propuesta CSS adaptable y cabeceras de seguridad. Las cinco pruebas de integración pasan; Clippy con `-D warnings` y compilación pasan. El servidor local responde en `http://127.0.0.1:3210/`. Es SSR, no todavía el frontend WebAssembly estático propuesto.

La incidencia de conexión quedó resuelta después de que la propietaria iniciara sesión: el dashboard confirmó que `librelula` estaba pausado y conservaba los datos. Se reanudó mediante `Resume project` y `Resume`, manteniendo el plan FREE. El panel confirmó `Restoration complete!`; la API Rust devuelve 200 con 980 libros declarados por Supabase y 41 páginas a 24 por página. Dos páginas reales devuelven 24 libros cada una sin IDs solapados; búsqueda `caos`: 2 resultados; búsqueda inexistente: 0. No se han descargado ni auditado las 980 fichas. Se revisó visualmente la primera página a 1280 y 390 píxeles, sin desbordamiento horizontal; algunas portadas ya vienen del origen como «Imagen no disponible» y queda revisión completa de imágenes y metadatos. La web canónica comprobada es `https://librelula.vercel.app`, no el alias antiguo con guion. El plan Free sigue sujeto a posibles pausas por inactividad.

La instrucción posterior exige conservar absolutamente toda la página original, no sustituirla por la demo. Se añadió un modo Axum que sirve el build original y sus imágenes sin alterar sus fuentes ni retirar el lector existente. Prueba en `http://127.0.0.1:3211/`; la demo queda en 3210. Las 100 pruebas del frontend y 9 pruebas Rust pasan, Clippy y compilación pasan. Se verificaron 89 respuestas HTTP idénticas a archivos de build/imágenes y ausencia de cambios en frontend, catalogo, images, API y supabase. Esto integra el servidor Rust, pero no convierte React a Rust ni prueba todavía todas las funciones privadas.

Respaldo de código/historial y archivos Rust sin commit verificado en `C:/Users/sofia/Documents/Librelula-backups/before-original-rust-20261215-081841/`; no es un respaldo de Supabase/Storage. Matriz de 17 pantallas y 6 pestañas de perfil en `docs/RUST_PRESERVATION.md`. La propietaria ya inició sesión en la aplicación local y se registraron diez recorridos/vistas de lectura. Biblioteca personal, reseñas, favoritos, actividad, colecciones, panel de clubes, catálogo y ficha cargan; las escrituras y el lector con guardado automático siguen sin probar.

Primer servicio funcional migrado a Rust: `GET /api/catalog/filters`, con activación solo en el build local mediante `VITE_RUST_CATALOG_FILTERS=true`. La respuesta se comparó exactamente con la RPC original de Supabase: 39 años y 13 géneros. El único archivo original modificado es `frontend/src/lib/catalogApi.js`, con una bifurcación opt-in; se añadieron un adaptador y sus pruebas. JSX, CSS, catálogo compilado original, imágenes, PHP y SQL no se modificaron. Pasan 102 pruebas frontend, 12 pruebas Rust, Clippy, formato y ESLint de los archivos frontend tocados. El servidor local se reinició y se comprobó que la sesión y el catálogo siguen disponibles.

Detalles y reproducción en `rust/README.md`. La migración funcional completa a Rust, QA privado/exhaustivo y despliegue del backend Rust continúan pendientes. Después se publicó la función de enlaces a perfiles en la web original `https://librelula.vercel.app`, con autorización explícita de producción: despliegue `dpl_8kkfEr1ytAmEpUPHwBMDkZnDsvtM`, Ready, 68/68 assets verificados y redirects legados conservados. Véase `docs/PROFILE_LINKS_RELEASE.md`. No se editaron libros ni se cambiaron planes. No se hicieron commits ni pushes: evitar que un futuro despliegue Git sobrescriba el cambio sin sincronizar antes el código por un flujo autorizado.

## Rust en la web pública

Autorizado por la propietaria el 22 de diciembre de 2026.
- La compilación de Vercel desde Git incluye la función Rust: `vercel.json`, `Cargo.toml`, `Cargo.lock` y `api/catalog.rs`, en la raíz. `API/` (en mayúsculas) es el PHP antiguo, otra carpeta en Linux.
- La función corre en Dublín (`dub1`), junto a la base de datos. Las rutas viven solo en `vercel.json`; `prepare_vercel.py` las lee de ahí. Una ruta nueva en Rust necesita su línea en ese archivo.
- Los interruptores `VITE_RUST_*` se encienden en `frontend/build.vercel.js`, que usa `npm run build:vercel` (Vercel limita `buildCommand` a 256 caracteres).
- Vuelta atrás inmediata: `vercel rollback` a un despliegue anterior. Vuelta atrás desde Git: quitar los interruptores de `frontend/build.vercel.js`; el frontend vuelve a consultar Supabase directamente.

## Autenticación y biblioteca personal (paso 4, iniciado)

`rust/src/session.rs` añade `GET /api/me` y `GET /api/me/library`. La API no tiene permisos propios: reenvía a Supabase el token de acceso de la sesión que trae cada petición (`Authorization: Bearer`) junto con la clave publicable, de modo que RLS decide qué ve cada persona.
- Nunca usa `service_role`, no guarda ni registra el token y no comparte cachés entre peticiones (`Cache-Control: no-store`, `Vary: Authorization`).
- Rechaza con 401, sin llamar a Supabase, cualquier petición sin token o con un token que no tenga forma de JWT. Una sesión caducada o desconocida también devuelve 401.
- Defensa en profundidad: solo acepta el perfil cuyo `id` coincide con el usuario de la sesión, y descarta cualquier fila de `user_books` ajena aunque RLS fallara.
- `/api/me/library` replica `getMyLibrary` (mismas columnas, orden y recuentos por estado). Quedan fuera los lomos personalizados y las ediciones visuales, que vienen de otras consultas.
- Pruebas de aislamiento en `rust/tests/session_library.rs`, con un Supabase simulado que aplica RLS por token. Incluyen peticiones simultáneas de dos personas y un RLS mal configurado a propósito.
- Escrituras en `rust/src/library_writes.rs`, con las mismas reglas que la web:
  - `PUT /api/me/library/{book_id}/status`: transiciones de `buildStatusPatch` (fechas, progreso y número de lecturas). Inserta la fila si no existe y comprueba antes que el libro esté en el catálogo.
  - `PUT /api/me/library/{book_id}/progress`: porcentaje, minutos o capítulos, como `saveCatalogUserBookProgress`. En modo capítulos también guarda el total en `book_reading_metadata`.
  - `PUT /api/me/library/{book_id}/score`: de 1 a 5, solo sobre una fila que ya existe (404 si no).
  - La fila nueva siempre lleva el `legacy_id` de la sesión, y un `PATCH` nunca cambia la propietaria.
- Quitar libros y reseñas en `rust/src/reviews.rs`, como `removeCatalogUserBook`, `saveBookReview` y `deleteBookReview`:
  - `DELETE /api/me/library/{book_id}`: borra solo la fila de la sesión.
  - `PUT /api/me/reviews/{book_id}`: puntuación entera de 1 a 5 o vacía. Si no es `rating_only`, exige la lectura terminada (403 si no) y guarda reseña, sensaciones (claves conocidas, sin repetir, máximo 5) y atmósfera (cada eje de 0 a 100, 50 por defecto).
  - `DELETE /api/me/reviews/{book_id}?target=rating|review|all`: borra solo la parte indicada.
  - Diferencias con la web: devuelve `{ok, book_id, message}` en vez de recargar todas las reseñas del libro, y un eje de atmósfera no numérico cuenta como 50 en vez de enviarse vacío. La lectura agregada de reseñas (`getBookReviews`) queda pendiente.
- Lectura de reseñas en `rust/src/review_read.rs`: `GET /api/books/{book_id}/reviews` replica `getBookReviews` con el mismo resumen, la misma distribución y el mismo orden (la propia primero, luego por fecha y por id; como mucho 100). Devuelve también la reseña propia, las sensaciones y la atmósfera de la comunidad y las opciones del formulario.
  - La sesión es opcional: sin `Authorization` consulta como visitante y no envía ningún token. Con él, reenvía el de la sesión. RLS decide qué filas se ven.
  - Un `Authorization` mal formado devuelve 401 en vez de tratarse como visitante.
  - Las sugerencias por sinopsis siguen los valores fijos de `main`; las de #56 aún no están fusionadas.
- **Conexión con el frontend, apagada por defecto** (`frontend/src/lib/rustSessionApi.js`):
  - `VITE_RUST_LIBRARY=true` lleva a Rust `getMyLibrary` (solo el perfil y las filas base; lomos y ediciones visuales siguen igual), `saveCatalogUserBookStatus`, `saveCatalogUserBookProgress`, `removeCatalogUserBook` y `updateLibraryScore`.
  - `VITE_RUST_REVIEWS=true` lleva a Rust `getBookReviews`, `saveBookReview` y `deleteBookReview`. Tras guardar o borrar, vuelve a leer las reseñas, como la web.
  - Sin estas variables, el build conserva sus consultas originales a Supabase.
  - El adaptador envía el token de la sesión actual al mismo origen. Las escrituras sin sesión no llegan a Rust, y los errores muestran el mensaje de Rust, nunca datos vacíos.
  - Con `VITE_RUST_LIBRARY`, puntuar un libro que no está en la biblioteca da error; la web original no avisaba.
- No probado contra Supabase real. Pendiente: activar los interruptores en una Preview y recorrerla con una cuenta de prueba.

## Inicio (portada personal)

- `GET /api/me/home` reúne la semana lectora, lo que leen las personas seguidas, la actividad y los clubes. Sustituye unas quince consultas del navegador por una.
- Todo va con el token de la sesión y las mismas consultas y límites que `homeDashboardFastApi.js`; RLS decide qué actividad se ve.
- Como en la web, una sección que falla queda vacía y el resto se muestra. Sin sesión, sin perfil o si falla la autenticación, devuelve un error.
- El navegador manda el principio y el fin de su semana, porque dependen de su zona horaria, y reparte las páginas por día.
- Se activa con `VITE_RUST_HOME=true`. Siguen en Supabase las lecturas actuales, el buscador rápido, publicar, comentar, dar «me gusta» y cambiar la meta semanal.

## Clubes de lectura (paso 5, iniciado)

Inventario de la versión original: `frontend/src/ClubesLectura.jsx` (≈3.200 líneas), `frontend/src/lib/clubsApi.js` y los scripts SQL `supabase/reading-clubs*.sql`. Incluye 10 tablas con RLS, capítulos con desbloqueo según el progreso (spoilers), citas y asistencia, publicaciones con reacciones y moderación, marcapáginas o logros, invitaciones por código, estantería del club y avisos de no leídos.

Primer servicio migrado: `GET /api/clubs/public` (`rust/src/clubs.rs`). Es la parte de clubes que no necesita sesión: replica la pestaña «Descubrir» (clubes públicos, los 18 más recientes, con su libro actual), usando la clave publicable y respetando RLS.
- No devuelve `invite_code` ni `owner_id`, y descarta cualquier club no público aunque RLS fallara.
- No devuelve el recuento de miembros ni las próximas citas recalculadas, porque esas RPC están reservadas a usuarios autenticados. Llegarán con el paso 4.
- `banner_url` e `icon_url` se devuelven tal como están guardados; la resolución de medios de Storage queda pendiente.
- Aún no está conectado al frontend: no hay interruptor `VITE_*` para clubes hasta comprobar la paridad con datos reales en Preview.

Segundo servicio, ya con la sesión del paso 4: `GET /api/me/clubs` (`rust/src/clubs_hub.rs`) replica `getClubsHub`, la pantalla «Mis clubes».
- Devuelve el perfil completado con `legacy_users`, tus clubes y los de «Descubrir», con libro actual, membresía, recuento de socios, propiedad y próxima cita recalculada.
- Firma los banners e iconos de `club-media` en Storage durante una hora; si no se puede, usa la URL pública, como la web.
- Todo va con el token de la sesión. Los clubes privados nunca aparecen en «Descubrir», ni siquiera si RLS fallara.
- Diferencia con la web: los clubes de «Descubrir» no incluyen `invite_code`, que la interfaz solo usa dentro de un club propio.
- Si no se puede recalcular la próxima cita, se usa la guardada. Un fallo en el recuento de socios es un error, nunca ceros.
- Se activa en el frontend con `VITE_RUST_CLUBS=true`, apagado por defecto.

Tercer servicio: `GET /api/me/clubs/{club_id}` (`rust/src/club_detail.rs`) replica `getClubDetail`, la ficha del club.
- Quien no es socia recibe solo la portada del club y su libro, sin `invite_code`, y no se piden sus mensajes.
- Las socias reciben socios, capítulos, mensajes de la lectura actual (los 150 más recientes de 240), reacciones, citas, logros, estantería y mensajes sin leer, igual que en la web.
- **Bloqueo de spoilers también en Rust.** La política RLS de `reading_club_posts` (`supabase/reading-clubs-v3.sql`) ya oculta los capítulos que la socia aún no puede leer. Como segunda capa, para quien no es propietaria ni moderadora, los mensajes de capítulos posteriores a `min(capítulo propio, capítulo abierto por el plan)` (la regla de `reading_club_can_access_chapter`) llegan sin texto, cita, imagen ni reacciones, con `locked: true`.
- Si falla `reading_club_unlocked_chapter`, se usa la columna guardada; si falla `reader_book_latest_updates`, se sigue sin ellas, como la web.
- Usa el mismo interruptor `VITE_RUST_CLUBS`.

Cuarto servicio: las acciones de una socia (`rust/src/club_writes.rs`).
- `POST /api/me/clubs/join` (con código), `PUT` y `DELETE /api/me/clubs/{club_id}/membership`, `PUT .../progress`, `PUT .../read` y `POST .../posts`.
- `POST /api/me/club-posts/{post_id}/reaction` y `PUT /api/me/club-posts/{post_id}/moderation`.
- Las reglas siguen en las funciones SQL y en RLS. Rust valida la entrada y la autoría sale siempre de la sesión, nunca del cuerpo de la petición.
- De los errores de Supabase solo se muestran los mensajes conocidos; el resto es un 502 genérico.
- Las imágenes se siguen subiendo a Storage desde el navegador. Rust solo acepta rutas de la carpeta propia de esa persona en ese club.
- Diferencias con la web: una acción de moderación desconocida se rechaza en vez de marcar el mensaje como spoiler, y los límites de 2.000 caracteres por mensaje y 500 por cita también se comprueban en el servidor.
- Usa el mismo interruptor `VITE_RUST_CLUBS`.

Quinto servicio: la gestión del club (`rust/src/club_admin.rs`).
- Citas: `POST /api/me/clubs/{club_id}/meetings`, `PUT` y `DELETE /api/me/club-meetings/{meeting_id}`.
- Miembros: `PUT` (rol) y `DELETE /api/me/clubs/{club_id}/members/{user_id}`.
- Club: `PUT .../settings`, `PUT .../chapters`, `PUT .../plan` y `DELETE /api/me/clubs/{club_id}`.
- Marcapáginas: `POST .../bookmarks` y `DELETE /api/me/club-bookmarks/{bookmark_id}`.
- Diferencias con la web: editar o borrar una cita sin permiso es un error 404, no un falso «guardado»; la visibilidad debe ser explícita; más de 160 capítulos se rechazan en vez de recortarse.
- Usa el mismo interruptor `VITE_RUST_CLUBS`.

Sexto servicio: crear clubes y cambiar su lectura (`rust/src/club_readings.rs`).
- `POST /api/me/clubs`, `POST /api/me/clubs/{club_id}/start-reading` y `POST /api/me/clubs/{club_id}/finish-reading`.
- Si no se pueden preparar los capítulos de un club nuevo, se borra para no dejarlo a medias, como en la web.
- Diferencias con la web: el nombre se limita a 80 caracteres antes de llegar a la base de datos y la visibilidad debe ser explícita.
- Usa el mismo interruptor `VITE_RUST_CLUBS`.

En clubes solo siguen yendo directos a Supabase la subida de imágenes a Storage y el buscador de libros al crear un club o elegir lectura.

## Resto de la web (paso 6)

Siete grupos de rutas con el mismo patrón: el token de la sesión, RLS como autoridad, la identidad siempre desde el perfil y mensajes propios en vez de los errores de Supabase. El código original sigue detrás de cada interruptor.

| Módulo | Rutas | Interruptor | Qué cubre |
| --- | --- | --- | --- |
| `social.rs` | `/api/me/social/*` | `VITE_RUST_SOCIAL` | Amigos, código Librélula, conexiones y notificaciones |
| `profile.rs` | `/api/me/profile/*`, `/api/profiles/{id}/overview` | `VITE_RUST_PROFILE` | Perfil lector y sus ajustes |
| `collections.rs` | `/api/collections/*` | `VITE_RUST_COLLECTIONS` | Colecciones públicas y de la biblioteca |
| `notebook.rs` | `/api/notebook/*` | `VITE_RUST_NOTEBOOK` | Post-its, mis reseñas, mis propuestas y moderación |
| `explore.rs` | `/api/explore/*` | `VITE_RUST_EXPLORE` | Sagas, descubrimiento, esperados, autores y texturas 3D |
| `editor.rs` | `/api/editor/*` | `VITE_RUST_EDITOR` | Alta, edición, importación y borrado de libros |
| `reader.rs` | `/api/me/reader/*` | `VITE_RUST_READER` | Actividad de Inicio, lector de ebooks y lomos personales |

Diferencias con la web original:
- Aprobar o rechazar una propuesta que ya no está pendiente da 404 en vez de moderarla otra vez.
- Los favoritos se comprueban antes de sustituir los anteriores. La sustitución no es una transacción: si fallan a la vez el guardado y la restauración, se pueden perder filas, como ya ocurría. Arreglarlo del todo exige una función SQL.
- Las colecciones privadas de otra persona no se piden, además de ocultarlas RLS.
- El ranking de recomendaciones se calcula en Rust; el navegador envía su fecha porque depende de la zona horaria.
- Los identificadores mal formados se rechazan antes de consultar Supabase.

Se quedan en el navegador: inicio de sesión, subidas y firmas de archivos en Storage y avisos en tiempo real.
