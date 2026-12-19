# Catálogo original servido por Rust

**Actualización:** el adaptador nativo ya compila y la API está alojada en una Preview protegida de Vercel: `https://libr-lula-rhvq52c3r-ghospi.vercel.app`, deployment `dpl_HfJV7A9ceJQGYfgzFQjJZyyYTkfp`, Ready. Se repitieron allí las 28 comparaciones y el recorrido de los 980 libros con igualdad exacta. La web canónica no se ha promovido a Rust. Estado, efectos de acceso de la CLI y límites de revisión visual en `RUST_VERCEL_PREVIEW.md`. Las secciones siguientes documentan la fase local anterior.

## Resultado comprobado

La copia local `http://127.0.0.1:3211/` conserva la interfaz original y ahora obtiene su catálogo mediante `GET /api/catalog/books` y los filtros mediante `GET /api/catalog/filters`.

La comparación real verificó **28 consultas coincidentes**, incluyendo las **17 páginas de hasta 60 libros** necesarias para recorrer los **980 libros aprobados**, con **980 IDs únicos**. Se comparó cada objeto completo con la respuesta original: no solo el total o los títulos. Es verificación de metadatos de lectura, no una copia restaurable de la base ni una auditoría de archivos PDF/EPUB.

**Producción:** este backend nuevo todavía no está desplegado. La web pública continúa con el despliegue de enlaces de perfiles ya comprobado. No se cambiaron planes, tablas, permisos ni datos. No hay commit ni push de esta fase.

## Qué se ha migrado y qué no

Flujo activado:

1. La interfaz React llama al adaptador `getCatalogBooks()` existente.
2. Si el build activa `VITE_RUST_CATALOG_BOOKS=true`, el adaptador consulta Rust en el mismo origen, sin reenviar la sesión de la persona.
3. Rust valida límites y consulta la RPC pública `catalog_books_page` usando exclusivamente la clave publicable.
4. La RPC existente mantiene su ordenación, filtros SQL, `security invoker` y condición `review_status = 'approved'`.
5. Rust deserializa los campos permitidos, descarta campos desconocidos, rechaza registros no aprobados y devuelve el contrato original de paginación.

Rust implementa el servicio HTTP, validación, consulta upstream y serialización. **No se ha trasladado el SQL ni la base de datos a Rust, ni reescrito React ni migrado las sesiones.** Los servicios personales y lectores permanecen en su implementación original.

Sin el flag del build se conserva exactamente la ruta RPC anterior. No hay fallback silencioso tras un error Rust: se muestra un error en vez de presentar falsamente un catálogo vacío.

## Contrato

Respuesta: `ok`, `books`, `page`, `page_size`, `total`, `total_pages`.

Los 22 campos por ficha de la RPC actual se conservan explícitamente:

`id`, `title`, `author`, `synopsis`, `cover`, `genre`, `year`, `pages`, `publisher`, `language`, `isbn`, `saga_name`, `saga_number`, `saga_key`, `hero_color`, `pdf_file`, `epub_file`, `review_status`, `created_at`, `themes`, `aesthetics`, `audiences`.

Las referencias de documentos ya pertenecen al contrato público aprobado original. Su conservación no descarga documentos ni modifica Storage o sus reglas. La API reducida de la demo `/api/books` sigue excluyéndolas.

| Parámetro GET | Comportamiento |
| --- | --- |
| `page` | 1–10000; por defecto 1 |
| `page_size` | 1–60; por defecto 24; la interfaz actual solicita 25 |
| `search` | Búsqueda original, hasta 160 caracteres Unicode |
| `genres` | Hasta 8 géneros separados por `\|`, cada uno de hasta 100 caracteres |
| `genre_mode` | `all` o el comportamiento original `any` |
| `year` | Año seleccionado como texto; máximo 32 caracteres |
| `book_id` | ID de libro original; máximo 160 caracteres |

Se conservan los espacios recortados y parámetros vacíos como `null` al consultar la RPC. Errores de proveedor/respuesta malformada/cuerpo superior a 2 MB: 502 con mensaje genérico. Sin configuración: 503. Parámetros fuera de límites: 400. Timeout upstream: 12 segundos, sin seguir redirecciones ni exponer detalles del proveedor.

## Pruebas ejecutadas

- **18 pruebas Rust aprobadas**: 6 del contrato nuevo y 12 existentes.
- **126 pruebas frontend aprobadas**, sin fallos ni omisiones.
- Rustfmt, Clippy con `-D warnings`, compilación y ESLint de los archivos tocados: correctos.
- Pruebas de integración frontend compilan el módulo real en memoria con Vite: build opt-in usa Rust; build por defecto usa la RPC original. Los servicios externos son dobles de prueba identificados, no libros reales simulados.
- Datos reales: página inicial y siguiente, búsquedas `Circe` y `caos`, ausencia de coincidencias, géneros any/all, año, criterios combinados, selección por ID, página más allá del final y catálogo aprobado completo. **28/28 comparaciones exactas.**
- Navegador integrado con la sesión existente: Inicio conservado; catálogo con 980 libros; botón de página 2; búsqueda `Circe` con una coincidencia; apertura de su ficha, con sinopsis, autora y controles originales de lector/PDF/EPUB visibles.
- No se pulsaron abrir lector, descargar, añadir, puntuar, importar ni guardar. No se considera probado el autoguardado del lector ni otras escrituras.
- Los **15 CSS** del nuevo build coinciden con los del paquete publicado. Los **67 archivos** del build local se sirvieron por HTTP con bytes idénticos al disco.
- `images/`, `catalogo/`, `API/` y `supabase/` no muestran cambios Git de esta fase. Los cambios sociales previos se conservan.

## Reproducción del contraste real

Desde `rust/`:

```sh
python scripts/verify_original_catalog.py \
  --public-config-bundle C:/Users/sofia/librelula/catalogo/assets/index-BxFyc2kr.js \
  --output C:/Users/sofia/librelula/rust/.local/original-catalog-contract-proof.json \
  --full
```

Requiere que esté activo el servidor local y que la RPC pública esté disponible. La herramienta lee solo la configuración ya publicada del bundle indicado, no `.env` ni credenciales de cuentas; conserva resultados parciales por lote y no registra claves ni cuerpos de libros. El origen puede configurarse con `--origin` para una comprobación futura autorizada tras desplegar.

Evidencia local:

- `rust/.local/original-catalog-contract-proof.json`
- `rust/.local/original-catalog-asset-proof.json`
- Build independiente: `rust/.local/catalog-original-dist/`
- Servidor de esta fase: proceso gestionado `proc_35faeb1d2232`, origen `http://127.0.0.1:3211/`.

## Despliegue Rust: documentación contrastada, integración aún pendiente

La documentación oficial confirma un runtime Rust nativo de Vercel, **Beta en todos los planes**, mediante `vercel_runtime` 2.x. El adaptador Axum documentado usa la característica `axum` y `VercelLayer`. Esto permite plantear la integración en el proyecto Hobby existente, sin otro proveedor, pero no demuestra todavía que el paquete concreto de Librélula compile o funcione alojado.

Desde Windows se debe enviar código fuente para que Vercel compile: la guía excluye expresamente Windows de los despliegues Rust precompilados locales. No subir el ejecutable `.exe` ni reutilizar sin adaptación el paquete estático de perfiles. El runtime comunitario antiguo `vercel-rust` está marcado como obsoleto; no utilizarlo como alternativa implícita.

La integración mínima pendiente es un handler API con binario único, Cargo en la raíz del paquete de despliegue y adaptación real del router. Los rewrites deben limitarse a las rutas de catálogo, nunca copiar el catch-all global del ejemplo standalone porque interceptaría React y sus assets. Probar primero una Preview del mismo proyecto y contrastar respuestas, errores, frontend y enlaces antes de promoverla. No se ha instalado el runtime ni realizado ese despliegue en esta fase.

Hobby incluye actualmente 1.000.000 invocaciones, 4 CPU-horas y 360 GB-horas mensuales de memoria provisionada. Es un plan gratuito con límites y posibles pausas, no capacidad ilimitada ni garantía de disponibilidad/gratuidad perpetuas. No autorizar cambios de plan ni sobreconsumo facturable.

Fuentes consultadas directamente:

- https://vercel.com/docs/functions/runtimes/rust
- https://vercel.com/kb/guide/vercel-functions-on-rust
- https://vercel.com/docs/plans/hobby
- https://vercel.com/docs/functions/limitations

No activar los flags Rust en el dominio público antes de comprobar ambos endpoints allí.
