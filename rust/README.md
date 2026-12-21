# Librélula Rust — primera entrega local

## Cambio de perfiles publicado

**Preview Rust posterior:** el runtime nativo `vercel_runtime 2.4.1` ya compiló en Vercel y sirve la API en `https://libr-lula-rhvq52c3r-ghospi.vercel.app` (protegida, Ready). Las 28 consultas y los 980 libros coinciden; filtros, assets y errores HTTP comprobados. Producción mantiene la release de perfiles. Ver `../docs/RUST_VERCEL_PREVIEW.md` para evidencia, acceso, credencial de automatización creada por CLI y revisión visual aún pendiente.

La función de navegación por nombre/avatar de lectoras está publicada en `https://librelula.vercel.app`, despliegue `dpl_8kkfEr1ytAmEpUPHwBMDkZnDsvtM`. Se verificaron 68/68 archivos del dominio canónico contra el paquete probado; la suite frontend actual pasa 122 pruebas. Detalles, límites y recuperación en `../docs/PROFILE_LINKS_RELEASE.md`. Este despliegue estático no publica el backend Rust ni completa la migración. El código de la función sigue local sin commit/push: sincronizarlo por un flujo autorizado antes de un futuro despliegue desde GitHub.

El servidor tiene dos modos separados: la demo de catálogo Rust de **solo lectura** (Leptos SSR, sin PDF/EPUB) y el modo de **interfaz original**, que sirve el build React existente sin retirar sus módulos, lectores ni funciones. La aplicación original no se ha reescrito todavía en Rust.

## Interfaz original conservada

Prueba local actual: `http://127.0.0.1:3211/`. Configurar juntas `LIBRELULA_FRONTEND_DIR` (build original con index.html y assets/) y `LIBRELULA_IMAGES_DIR` (solo imágenes públicas). Sin esas variables se mantiene el modo demo. No apuntar al repositorio completo. La configuración Supabase del build original sigue siendo pública y sus operaciones usan los permisos originales; la API reducida de la demo no sustituye sus contratos.

La construcción de prueba está en `.local/original-dist/` y no sobrescribe `catalogo/`. Se construyó con Vite desde las fuentes originales, con las variables públicas del proyecto y un `envDir` vacío para no leer `.env`. Windows bloquea ejecutables en uso: para mantener la demo sin detenerla, esta fase se compiló con `CARGO_TARGET_DIR=C:/Users/sofia/librelula/rust/target/original-mode`. Antes de reconstruir un ejecutable que esté sirviendo, detener ese proceso propio o usar otro target de pruebas.

Ver alcance, respaldo, matriz y límites de verificación en `../docs/RUST_PRESERVATION.md`. La propietaria inició sesión en la aplicación local y se comprobaron diez vistas/recorridos de lectura, sin editar datos. Las acciones de guardado y el lector con progreso automático aún no están verificados. Los 89 archivos de build/imágenes se comprobaron por HTTP también después del primer cambio funcional.

Primer servicio migrado: compilar el frontend con `VITE_RUST_CATALOG_FILTERS=true` hace que `getCatalogFilterOptions()` consulte `GET /api/catalog/filters` en Rust. Esta variable es del **build frontend**, no del proceso servidor. Sin ella se conserva el camino Supabase original. La respuesta real se comparó exactamente con la RPC original: 39 años y 13 géneros. No se modificaron JSX ni CSS ni se conectó el catálogo original al contrato reducido de la demo.

## Catálogo original completo: segunda pieza migrada

`GET /api/catalog/books` conserva el contrato original de la RPC, incluidos los 22 campos por ficha y las referencias documentales existentes, por separado de la demo reducida. Activación exclusiva del build local: `VITE_RUST_CATALOG_BOOKS=true`. La interfaz original utiliza este endpoint para búsqueda, paginación, géneros any/all, año y selección por ID. Con el flag desactivado se conserva la RPC anterior; una prueba de integración compila y ejecuta ambos caminos.

Comparación real: **28/28 consultas exactas**, con recorrido de las **17 páginas de hasta 60 libros**, **980 registros y 980 IDs únicos**. El navegador autenticado comprobó catálogo, página 2, búsqueda Circe y ficha, sin abrir el lector ni guardar cambios. Los 15 CSS se conservaron y 67/67 archivos del build se contrastaron por HTTP. Pasan **18 pruebas Rust y 126 frontend**; formato, Clippy, build y ESLint correctos.

Esta fase se sirve en `http://127.0.0.1:3211/` desde `.local/catalog-original-dist/`. **El backend todavía no está publicado**; producción conserva la release de perfiles y no requiere estos endpoints. Ver `../docs/RUST_CATALOG_CONTRACT.md`, pruebas en `tests/original_catalog.rs` y contraste reproducible en `scripts/verify_original_catalog.py`. Supabase sigue ejecutando la RPC/SQL; autenticación, escritura y React todavía no están migrados.

## Qué hace cada pieza

- `Cargo.toml`: bibliotecas y configuración del proyecto. `Cargo.lock` fija las versiones resueltas para repetir la construcción.
- `src/main.rs`: lee configuración, abre el puerto y arranca el servidor. Por defecto escucha exclusivamente en `127.0.0.1:3210`.
- `src/lib.rs`: rutas HTTP, validación de consultas, cliente de catálogo y cabeceras de seguridad.
- `src/ui.rs`: componentes Leptos que convierten el catálogo en HTML. La búsqueda funciona con un formulario GET y no necesita JavaScript.
- `static/app.css`: propuesta visual editorial en crema y verde, con adaptación a móvil.
- `tests/web.rs`: pruebas de integración; el servidor Supabase de estas pruebas es un doble local con datos ficticios identificados como prueba. Nunca alimenta el servidor de uso real.

## Ejecutar y comprobar

Desde `rust/`, con Cargo disponible en PATH:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
cargo run --locked
```

En sesiones abiertas antes de instalar Rust puede ser necesario invocar `C:/Users/sofia/.cargo/bin/cargo.exe`.

Variables de entorno del proceso:

| Variable | Uso |
| --- | --- |
| `SUPABASE_URL` | URL HTTPS del proyecto de datos autorizado |
| `SUPABASE_PUBLISHABLE_KEY` | Clave **pública** con prefijo `sb_publishable_`; el arranque rechaza claves secretas/service_role |
| `HOST` | `127.0.0.1` por defecto; un proveedor de hosting puede requerir `0.0.0.0` |
| `PORT` | `3210` por defecto |
| `LIBRELULA_FRONTEND_DIR` | Activa el frontend original compilado en lugar de la demo; requiere también imágenes |
| `LIBRELULA_IMAGES_DIR` | Directorio de imágenes públicas originales, nunca la raíz del código |

No se cargan automáticamente archivos `.env`. No poner claves privadas en el repositorio. Sin configuración, la portada explica el problema y responde 503, sin simular datos.

El proceso local de esta sesión recibe la configuración pública ya publicada en el bundle de la aplicación existente. No se leyeron `.env` ni se imprimió la clave. Tras reanudar el proyecto Supabase se comprobó que esta configuración vuelve a permitir consultas reales de solo lectura.

## Rutas y límites

- `GET /`: interfaz en español.
- `GET /api/books?search=...&page=1&page_size=24`: contrato bibliográfico limitado a `id`, `title`, `author`, `cover`, `genre` y `year`, con totales y paginación. Los campos adicionales de Supabase, incluidos documentos, se descartan.
- `GET /app.css`: estilos.
- `GET /health`: vitalidad del proceso, no disponibilidad de Supabase.
- `GET /api/catalog/filters`: contrato original de filtros (`ok`, `years`, `genre_counts`), con lectura pública autorizada de la RPC existente, timeout y límite de cuerpo. Los errores no exponen detalles del proveedor.

La búsqueda usa `catalog_books_page`, la RPC existente del proyecto, conservando su ordenación y filtros de permisos. Se admite página 1–10000, tamaño 1–60 y búsqueda de hasta 160 caracteres. La consulta tiene timeout de 12 segundos, no sigue redirecciones y limita a 2 MB el cuerpo de respuesta. Los errores externos devuelven un mensaje genérico, sin credenciales ni datos internos.

Las rutas nuevas Rust no implementan todavía operaciones de escritura, sesiones personales o reseñas editables. En modo original esas funciones y los lectores se conservan en React/Supabase y no se consideran migrados. No se han ejecutado migraciones de esquema ni despliegue público.

## Verificación realmente ejecutada

- Compilación: correcta.
- Pruebas Rust: **12 aprobadas, 0 fallos**. Suite frontend: **102 aprobadas, 0 fallos**, conservando las 100 anteriores. ESLint de los archivos frontend modificados: correcto.
- Clippy con advertencias tratadas como errores: correcto.
- Pruebas cubren catálogo sin configurar, consulta/paginación y exclusión de documentos, parámetros inválidos, escape de HTML y rechazo de portada `javascript:`, y vitalidad/cabeceras de seguridad.
- Arranque real y HTTP: `/health` 200; `/app.css` 200; consulta inválida 400.
- Arranque con una clave que no es publishable: rechazado.
- Interfaz abierta y texto verificado en el navegador integrado en `http://127.0.0.1:3210/`.
- Tras la reanudación, la consulta real devuelve **HTTP 200**, con un total declarado por Supabase de **980 libros y 41 páginas** a 24 por página. Se comprobaron dos páginas de 24 libros sin IDs solapados; esto no equivale a una auditoría de las 980 fichas.
- Búsqueda real `caos`: 2 resultados; búsqueda de prueba inexistente: 0 resultados. Se comprobó que las respuestas siguen sin campos PDF/EPUB.
- HTML real: HTTP 200 y 24 tarjetas en la primera página.
- Revisión visual en navegador de prueba a 1280 y 390 píxeles: sin desbordamiento horizontal; tarjetas, búsqueda y texto visibles. Capturas y comprobaciones en `.local/`, excluidas de Git. Algunas portadas de origen son imágenes de «Imagen no disponible» y otras no estaban cargadas en el primer muestreo; no se ha auditado todo el catálogo ni reparado esos datos.

## Incidencia de datos resuelta: proyecto pausado

La URL de inicio de la ficha GitHub, `https://libr-lula.vercel.app`, devolvió 404. La documentación del repositorio identifica `https://librelula.vercel.app`, que devolvió 200.

Tanto el bundle local como el bundle actual de esa web apuntan a `https://bpdjcnhmdydzureeyyod.supabase.co`. Antes de reanudarlo fallaba la resolución DNS para ese host; una consulta independiente devolvió **3 (NXDOMAIN)**. La causa se confirmó después en el dashboard, no se dedujo de DNS solamente.

La propietaria inició sesión directamente en el navegador integrado, sin enviar credenciales por el chat. El dashboard confirmó que el proyecto estaba **pausado**, que sus datos se conservaban y que pertenecía al plan **FREE**. Se pulsaron `Resume project` y la confirmación `Resume`, sin elegir Pro. Durante el arranque se observaron DNS restablecido, estado `Coming up...` y respuestas temporales 521 del proveedor. Después el panel confirmó `Restoration complete!` y las consultas reales desde Rust devolvieron 200.

Se reanudó el servicio existente; no se migraron ni editaron libros, permisos, planes ni la web publicada. El plan Free puede volver a pausar proyectos por inactividad; esta reanudación no garantiza disponibilidad permanente. No se han creado tareas para evitar artificialmente las pausas.

## Arquitectura aún pendiente

Esta entrega utiliza **Leptos SSR en un servidor Axum**, no un frontend WebAssembly estático. Es una primera ruta funcional de servidor/interfaz. La separación futura para hosting estático, hidratación/WASM, autenticación, caché y despliegue gratuito sigue pendiente de implementación y pruebas. No dar por demostrado un despliegue en Cloudflare Pages a partir de este código SSR.
