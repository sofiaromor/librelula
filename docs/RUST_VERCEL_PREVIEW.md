# Rust en Vercel — Preview comprobada

## Resultado real

- Proyecto existente: `ghospi/libr-lula`, `prj_VvrcGLo2CGQpJj4gwO6WameOlHZN`.
- Plan consultado antes de enviar: **Hobby**. No se contrató otro servicio ni se cambió de plan.
- Preview: https://libr-lula-rhvq52c3r-ghospi.vercel.app
- Deployment: `dpl_HfJV7A9ceJQGYfgzFQjJZyyYTkfp`.
- Vercel confirmó **Ready**, target **preview**, función nativa `api/catalog`, región `iad1`, tamaño mostrado **2.82 MB**.
- Compilación remota Linux desde fuente: duración mostrada **4m 33s**, máquina básica del plan. No se subió ningún ejecutable Windows.
- Producción sigue siendo `dpl_8kkfEr1ytAmEpUPHwBMDkZnDsvtM`, https://librelula.vercel.app. Se volvió a consultar su ID y su HTML coincide con el paquete público anterior. **No se promovió esta Preview.**

## Código y arquitectura

- `rust/vercel/Cargo.toml` y `Cargo.lock`: adaptador con `vercel_runtime = 2.4.1`, característica `axum`, y dependencia del servidor existente.
- `rust/vercel/api/catalog.rs`: adapta el router mediante `VercelLayer`. No abre un puerto TCP en Vercel ni sirve React desde la función.
- `rust/src/lib.rs`: `api_routes` compartida y validador `public_catalog_client`. Rechaza URL sin HTTPS, credenciales en URL, rutas/query/fragmento inesperados y claves que no sean publicables. Los errores no exponen valores.
- `rust/src/main.rs`: reutiliza la misma validación en el servidor local.
- `rust/tests/api_only.rs`, `public_config.rs`: aislamiento del router y configuración pública segura.
- `rust/scripts/prepare_vercel.py`: empaqueta solo fuentes permitidas y assets públicos; rechaza sobrescribir un staging previo y conserva un manifiesto SHA-256.
- `rust/scripts/test_prepare_vercel.py`: prueba del empaquetador con fixtures sintéticas, sin cuentas ni llamadas de proveedor.
- `rust/scripts/verify_original_catalog.py`: contraste real por HTTP directo, sin invocar la CLI de Vercel.

El paquete de 78 archivos contiene 68 archivos públicos y los fuentes necesarios para la función. Solo se reescriben `/api/catalog/books`, `/api/catalog/filters` y `/health` hacia `/api/catalog`; no hay catch-all sobre React. Se conservan las entradas PHP antiguas. Los fuentes Cargo/Rust se compilan, pero no se publican como archivos accesibles.

La función recibe para este deployment las dos variables públicas del proyecto, extraídas del bundle público ya usado en las pruebas; no se leyeron los valores ocultos de Vercel ni archivos `.env`. No se cambiaron variables globales del proyecto. No se usan sesiones lectoras ni claves administrativas para consultar metadatos aprobados.

## Comprobaciones realmente ejecutadas

- **20 pruebas Rust**, **126 frontend** y **1 prueba Python de empaquetado**, todas aprobadas.
- Rustfmt, Clippy con `-D warnings`, `cargo check` del adaptador, `git diff --check`: correctos.
- `/health`: HTTP 200 real en Vercel.
- **28/28 consultas alojadas coincidentes** con la RPC original, incluyendo el recorrido de **980 registros aprobados, 980 IDs únicos y 17 páginas de hasta 60 libros**.
- Filtros alojados: objeto completo idéntico al original, con **39 años y 13 géneros**.
- **67 assets no HTML** idénticos byte a byte al staging. El HTML conserva los bytes originales más un único sufijo observado: el script oficial de la barra Preview `https://vercel.live/_next-live/feedback/feedback.js`, con el ID exacto de este deployment. Se comprobó igualdad exacta al retirar solo ese sufijo conocido; no se normalizó ni ignoró HTML arbitrario.
- **10 casos HTTP** correctos: health y filtros 200; tamaño de página inválido 400; POST de catálogo 405; ruta inexistente, `.env`, `Cargo.toml` y fuente Rust 404; dos redirects PHP 307 conservando sus parámetros.
- No se ejecutaron migraciones SQL ni acciones de escritura de la aplicación, ni se abrieron lectores para evitar autoguardados.

## Acceso, seguridad y límites de la revisión

La Preview está **protegida por autenticación de Vercel**. Las pruebas HTTP se hicieron mediante la CLI autorizada, no como visitante anónimo. El navegador integrado mostró el login Vercel y no tiene una credencial guardada para ese origen: **la revisión visual y los clics autenticados en esta Preview no se han realizado**. No se copiaron cookies ni se eliminó esa protección. La interfaz equivalente ya se había probado localmente; eso no sustituye la revisión visual alojada.

**Efecto de la CLI que queda registrado:** `vercel curl` creó automáticamente una credencial privada “Protection Bypass for Automation” para este proyecto. Su valor no se mostró ni se guardó en los informes. La CLI indicó que permanece hasta su revocación; no se ha revocado. Esta credencial permite las pruebas automatizadas autorizadas, pero no demuestra acceso público a la Preview ni equivale a desactivar Vercel Authentication. Revisar su continuidad/revocación dentro de la gestión de acceso del proyecto.

No se hizo commit, push ni merge. Antes de futuros despliegues desde GitHub hay que sincronizar por un flujo autorizado las fuentes locales para no perder la migración ni los enlaces de perfiles. El runtime nativo permanece Beta; Hobby tiene cuotas y posibles pausas, no gratuidad ni capacidad ilimitadas.

## Evidencia conservada

Bajo `rust/.local/`:

- `native-catalog-preview-v1/`: fuentes y estáticos realmente enviados.
- `native-catalog-preview-v1-manifest.json`: inventario y hashes del paquete.
- `native-catalog-preview-v1-deploy.txt`: recibo de deployment con clave pública omitida.
- `native-catalog-preview-v1-contract.json`: contraste alojado de las 28 consultas.
- `native-catalog-preview-v1-http.json`: recursos, errores, redirects y producción intacta.
- `native-catalog-preview-v1-filter-proof.json`: igualdad de filtros y recuento de pruebas Rust.
- `verify_native_preview_http.py`: comprobación específica de este deployment.

El registro anterior describe la verificación histórica, no el procedimiento actual. Se retiró `vercel curl` del verificador para que no pueda alterar el control de acceso. Usar `--origin` con el servidor local o un origen HTTP público autorizado; revisar una Preview protegida aparte mediante el acceso normal de Vercel. Esta modificación no revoca la credencial histórica.

## Puerta de producción

La API Rust alojada y los recursos están comprobados. Sigue pendiente la revisión visual con acceso Vercel, el cierre de la credencial de automatización y la decisión de promoción, conservando el deployment anterior como recuperación. No llamar a la migración completa: SQL, Supabase, autenticación, escrituras, lectores y React aún conservan sus implementaciones originales.

## Compatibilidad incorporada después de esta Preview

El servidor Axum y el empaquetador de la próxima Preview conservan el alias de producción `/librelula/images/covers/` hacia las portadas públicas. La prueba de integración verifica HTTP 200, MIME JPEG y bytes idénticos con la portada real de Trenza, además de HTTP 404 para imágenes ausentes y rutas heredadas ajenas a portadas. Pasaron 21 pruebas Rust y una de empaquetado. Este cambio está comprobado localmente; no modifica la Preview ya alojada ni producción.

Para preparar nuevos paquetes, pasar `--public-manifest` con un inventario revisado `{"files": [{"path": "index.html", "sha256": "…"}, …]}`. Las rutas `assets/` salen del build revisado y las rutas `images/` del directorio público del repositorio. Solo se copian entradas declaradas y con la huella esperada; los enlaces se rechazan. `--manifest` sigue siendo el informe de salida, no la lista de entrada.
