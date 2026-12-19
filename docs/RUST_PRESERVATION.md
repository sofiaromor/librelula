# Librélula original sobre Rust — conservación y validación

## Instrucción vigente

Aplicar la migración a la página original conservando absolutamente todo. No sustituirla por la demo editorial simplificada. Mantener el diseño, los módulos, los datos, los permisos y los archivos existentes. La exclusión previa de PDF/EPUB de la demo no autoriza eliminar ni desactivar el lector de la aplicación original.

## Cambio realmente aplicado

El servidor Axum tiene ahora un modo explícito para servir el frontend original compilado y las imágenes existentes, sin reescribir HTML, CSS ni JavaScript:

- `LIBRELULA_FRONTEND_DIR`: directorio de build con `index.html` y `assets/`.
- `LIBRELULA_IMAGES_DIR`: directorio de imágenes públicas. Nunca apuntar al repositorio completo.
- Si falta un directorio o el build no es válido, el proceso falla; no presenta la demo en su lugar.
- Solo se publican la entrada HTML, `/assets/` y `/images/`, además de las rutas Rust ya existentes. No se ejecuta PHP ni se expone el árbol del repositorio.
- `/index.php` y `/librelula/index.php` redirigen conservando los parámetros de libro/perfil.
- La política CSP de la demo, que prohíbe JavaScript, no se aplica al frontend original: rompería React y los lectores.

Prueba local: `http://127.0.0.1:3211/`.
La demo anterior sigue separada en el puerto 3210.

**Esto cambia el servidor que entrega la aplicación; no convierte todavía sus componentes React a Rust ni sus operaciones de Supabase a una API nueva.** Las operaciones originales continúan usando sus clientes y permisos originales. En particular, el contrato reducido de `/api/books` de la demo no se conecta como sustituto del contrato completo del frontend.

## Respaldo

Copia verificada de código e historial Git y archivos Rust sin commit:

`C:/Users/sofia/Documents/Librelula-backups/before-original-rust-20261215-081841/`

Contiene `repository.bundle`, `manifest.json` con SHA-256 y `working-files/`. `git bundle verify` terminó correctamente. Revisión original: `8689384dfb519fab42c8cb4af9a7641c33331748`.

No es una copia de la base de datos de Supabase, sus cuentas ni Storage. No contiene archivos `.env` o archivos locales ignorados ajenos al código respaldado. No se ejecutaron migraciones de datos ni operaciones de escritura sobre libros.

## Inventario de conservación

Las 17 pantallas distintas verificadas programáticamente en `frontend/src/App.jsx` permanecen en las fuentes:

| Pantalla | Función |
| --- | --- |
| home | Inicio |
| catalog | Catálogo |
| collection | Colección |
| collection-create | Creación de colección |
| author | Ficha de autor |
| clubs | Clubes |
| profile | Perfil |
| public-collections | Colecciones públicas |
| add-friends | Amigos |
| library | Biblioteca personal |
| login | Acceso y registro |
| add-book | Alta/importación de libro |
| catalog-import | Importación JSON administrativa |
| detail | Ficha de libro |
| reader | Lector existente PDF/EPUB |
| edit | Edición |
| saga | Sagas |

Pestañas de perfil: summary, collections, shelf, activity, favorites y reviews.

El inventario de fuentes no demuestra por sí solo que todas las acciones funcionen. No marcar ninguna operación autenticada como verificada sin ejecutarla de forma segura.

## Pruebas ejecutadas

- Suite frontend: 102 aprobadas, 0 fallos (incluye las 100 pruebas anteriores).
- Suite Rust: 12 aprobadas, 0 fallos (5 de la demo, 4 del modo original y 3 de filtros).
- Clippy con `-D warnings`: correcto. Compilación y formato Rust: correctos.
- Build original desde sus fuentes: correcto, con advertencia de chunks grandes. Se construyó en `rust/.local/original-dist/`, no en `catalogo/`, usando solo las variables públicas y un `envDir` vacío; no se cargaron archivos `.env`.
- 89 archivos de build e imágenes comprobados por SHA-256 contra sus respuestas HTTP: idénticos al disco.
- En la fase inicial no había cambios en las fuentes originales. La primera migración funcional modifica únicamente `frontend/src/lib/catalogApi.js` para activar opcionalmente los filtros Rust; añade un adaptador y dos pruebas. JSX, CSS, `catalogo/`, imágenes, PHP y SQL permanecen sin cambios.
- Endpoint Rust en 3211: consulta bibliográfica real con total de 980 libros.
- Navegador de prueba: portada original carga con logo, ilustración, estilos y navegación; sin desbordamiento horizontal en el tamaño de escritorio probado.
- Al abrir catálogo sin sesión aparece la protección original de acceso. No se desactivó ni se inyectó una sesión falsa.
- Las pruebas verifican que archivos privados, código de configuración y rutas de escape no se sirvan; los assets inexistentes no devuelven HTML por error.

Evidencia local generada en `rust/.local/original-preservation-report.json` y capturas en `.local/`, excluidas de Git.

## Sesión autenticada y primer servicio migrado

La propietaria inició sesión en la aplicación local. Se registraron 10 comprobaciones de lectura: las seis pestañas del perfil, biblioteca, panel de clubes, búsqueda de catálogo y ficha de libro. La estantería mostró 97 libros; catálogo, 980. La búsqueda Circe devolvió una coincidencia. Se visualizaron reseñas y datos existentes sin editarlos; no se abrió el lector ni el chat del club para evitar guardados automáticos de progreso o marcas de lectura. Esto no equivale a probar todas las acciones ni a comprobar exhaustivamente los registros.

Se implementó `GET /api/catalog/filters` en Rust. Su respuesta real coincide exactamente con la RPC original `catalog_filter_options`: 39 años y 13 géneros. El frontend original lo utiliza solo al compilar con `VITE_RUST_CATALOG_FILTERS=true`; sin esa variable mantiene su consulta Supabase. Se activó únicamente en el build local. Si el servicio falla o devuelve datos mal formados, muestra un error en lugar de simular un catálogo vacío.

Después de reconstruir y reiniciar solo el servidor local, la sesión siguió abierta y se comprobó otra vez el catálogo original. Los 89 archivos de build e imágenes se volvieron a verificar por HTTP. Evidencias privadas, sin credenciales: `.local/authenticated-qa.json`, `.local/filter-migration-proof.json` y `.local/original-preservation-report.json`.

## Pendiente antes de sustituir la web pública

1. Completar las pruebas privadas pendientes: amigos/notificaciones, permisos administrativos y lector/progreso con fixtures seguros.
2. Verificar operaciones de creación, edición y borrado en un entorno de prueba. No tocar datos reales sin un plan seguro y respaldo de datos.
3. Comparar la experiencia móvil y las rutas de retorno/enlaces profundos.
4. Respaldar datos y Storage antes de cualquier migración de esquema futura.
5. Completar la migración funcional Rust por módulos, evitando pérdidas de campos o cambios de permisos.
6. Validar alojamiento gratuito, autenticación, origen y recuperación antes del cambio público.

No se hizo commit, push ni despliegue. La web pública continúa intacta. No se han contratado servicios ni cambiado planes.
