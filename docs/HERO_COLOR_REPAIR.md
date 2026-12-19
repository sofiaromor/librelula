# Fondo de ficha según la portada — reparación publicada

## Resultado

Publicado y verificado en https://librelula.vercel.app. Deployment `dpl_FgTShKiEQGk1jQk2SvxNmu1k8cUJ`, Ready, production, alias canónico confirmado mediante una inspección independiente después de publicar. Vercel sigue en Hobby; no se cambiaron planes, proveedores ni permisos.

## Causa reproducida

`BookDetailImpl.jsx` utilizaba exclusivamente `hero_color`/`heroColor` guardado y elegía `#4A4A52` cuando faltaba. No intentaba calcular el color de la portada que estaba mostrando.

El catálogo público real confirmó que `f233e54c-d0e4-4772-8502-9301944468dc` (A cinco segundos de ti) conserva `hero_color: ""`. Su portada de Casa del Libro devuelve HTTP 200, image/webp y Access-Control-Allow-Origin: *. Trenza del mar Esmeralda tiene un verde guardado, `#2C4C24`. La diferencia no era una portada ausente ni un fallo del CSS.

Se reprodujo la ficha autenticada real en localhost: su fondo era RGB(74,74,82). La comprobación de píxel que exigía verde falló antes de conectar la extracción y pasó después, con RGB(110,142,56). Las capturas son de la interfaz real local contra los datos existentes, no maquetas ni respuestas de API inventadas.

## Corrección

- `frontend/src/heroColor.js`: resolver asíncrono que conserva colores guardados válidos, pero calcula desde la portada si falta el color, es inválido o coincide con el gris de reserva. Reutiliza el muestreador por población de píxeles de `book3dPalette.js`, no una muestra de acento más saturada. Oscurece los colores claros conservando su tono. También normaliza espacios en colores heredados.
- `frontend/src/useBookHeroColor.js`: resolución ligada al ID, URL y color guardado; cancela resultados obsoletos al navegar. No escribe en la base de datos.
- `frontend/src/BookDetailImpl.jsx`: usa el hook antes de cualquier retorno condicional y normaliza la ruta de portada con el `publicUrl` existente.
- `frontend/tests/bookHeroColor.test.js`: siete pruebas específicas. Se observó el fallo antes de implementar el resolver y el fallo de normalización antes de corregirlo.

No se cambió la extracción de colores de las subidas ni se sustituyeron portadas. Si una imagen falta o el proveedor impide leer sus píxeles, continúa existiendo un fondo neutro seguro; no se inventa un color.

## Verificación y preservación

- 135 pruebas frontend aprobadas, cero fallos.
- ESLint de los archivos afectados y `git diff --check`: correctos.
- Build de producción con configuración pública del paquete ya publicado; no se leyeron `.env` ni archivos de credenciales. Los flags Rust siguen desactivados: esta reparación no promueve la Preview Rust.
- Los 15 CSS resultantes son idénticos byte a byte tanto entre antes/después como respecto del despliegue anterior: sin cambios de diseño.
- Antes de publicar se verificaron los 68 archivos públicos anteriores por HTTP. Se conservaron todos los assets anteriores excepto el HTML de entrada, que ahora apunta al código corregido. Mantener los chunks anteriores evita romper clientes ya abiertos.
- Después de publicar se verificaron 87/87 archivos estáticos por SHA-256 contra el paquete probado, sin usar bypass de protección. El alias de producción se leyó nuevamente y apunta al nuevo deployment.
- Routing idéntico al anterior, incluida la compatibilidad de portadas `/librelula/images/covers/` y las entradas PHP. La portada heredada de Trenza devuelve HTTP 200.
- No se ejecutaron migraciones, importaciones, borrados ni escrituras bibliográficas; no se alteraron documentos, bibliotecas ni progreso. La consulta pública del libro de prueba fue idéntica antes y después.

## Límites observados

La revisión visual autenticada fue local, sobre el mismo frontend y los datos reales; la identidad de los archivos publicados se comprobó independientemente. El navegador integrado no tiene una sesión de Librélula en el origen de producción y muestra el control de acceso al explorar; no se eludió. No se afirma una revisión autenticada visual de todas las fichas de producción.

El build mantiene el aviso preexistente de chunks grandes. No se hizo commit ni push: un despliegue Git futuro debe incluir estos cambios para no perder la reparación.

## Evidencia y recuperación

Directorio `rust/.local/hero-color-fix/`:

- `app-before/`, `app-after/`: builds separados.
- `before.png`, `after.png`: recortes de las fichas reales del navegador.
- `live-case-before.json`, `live-case-after.json`: lecturas del catálogo público.
- `local-verification.json`, `production-verification.json`.
- `release-v1/`, `release-manifest.json`: paquete publicado y huellas.
- `build-app.mjs`, `prepare-release.py`, `verify-production.py`: procedimientos utilizados.

El despliegue anterior para recuperación es `dpl_CBFyK8zwEsYET5TaXyK3Aajqiif1`; su staging `rust/.local/cover-routes-release-v1/` se conserva intacto.
