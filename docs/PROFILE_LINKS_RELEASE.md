# Enlaces a perfiles de lectoras — preparación de producción

## Alcance autorizado

La usuaria pide que pulsar el nombre o avatar de una persona abra su perfil desde cualquier sección, con el ejemplo concreto de «kis» en Inicio. Solicita llevar el cambio a producción. Esto autoriza este despliegue web; no autoriza gastos, cambios de privacidad o publicar redes sociales.

## Estado real

**Desplegado y verificado en https://librelula.vercel.app.** La propietaria completó la autorización oficial de Vercel. Se identificó el proyecto correcto `ghospi/libr-lula` (`prj_VvrcGLo2CGQpJj4gwO6WameOlHZN`), cuyo dominio canónico es `librelula.vercel.app`, y se comprobó que la cuenta conserva el plan Hobby. No se creó otro proyecto ni se cambió de plan.

Despliegue nuevo: `dpl_8kkfEr1ytAmEpUPHwBMDkZnDsvtM`, URL `https://libr-lula-cdz4xo58f-ghospi.vercel.app`. La CLI devolvió READY/production y una consulta posterior de `vercel inspect https://librelula.vercel.app` confirmó ese mismo ID, estado Ready y alias canónico. Se descargaron los 68 archivos del dominio canónico y todos sus SHA-256 coincidieron con el paquete probado. La portada pública cargó correctamente en el navegador integrado. No había sesión lectora en ese origen, por lo que las dos interacciones con kis se verificaron con sesión local usando los assets coincidentes, no manualmente con sesión en producción.

Punto de recuperación anterior: `dpl_GY6YjjBa3Jpsce5ZTM5UXVfcqxFD`, `https://libr-lula-5wtfql5yu-ghospi.vercel.app`. Se conservó su identificación antes del despliegue. No se realizó rollback.

Existe trabajo relacionado que ya estaba sin commit en `feat/profile-links-everywhere` al iniciar esta fase. Se revisó y completó, sin descartarlo ni reemplazarlo por un diseño nuevo. No se hizo commit ni push.

## Implementación

- Componente compartido `ProfileLink`: enlaces reales por UUID de perfil, con etiqueta accesible, navegación interna y comportamiento nativo de Ctrl/Cmd/Shift-clic. Identificadores antiguos numéricos o inválidos no generan destinos inventados.
- Inicio: avatares y nombres en actividad, comentarios y «Amigos leyendo».
- Amigos: resultados y personas seguidas; no confundir el perfil seleccionado con el perfil propio.
- Perfil: nombre del círculo lector, manteniendo separados el botón de avatar y la apertura del libro.
- Ficha: identidad de la persona del hilo y autoras de reseñas. La API resuelve el UUID desde el identificador legado usando las políticas existentes; si no está autorizado o no puede resolverse, no fabrica enlaces.
- Clubes: mensajes, respuestas, autora de respuesta en composición, avatares de miembros, reseñas de lecturas terminadas y nombres en vistas previas de conversaciones. Se conserva el contexto para volver al club.
- Notificaciones: nombre/avatar abren el perfil; la acción de la notificación queda separada y sigue disponible. No anidar enlaces dentro de botones.
- Ajustes CSS puntuales conservan las dimensiones de avatares y el diseño de las tarjetas al introducir enlaces.
- No se cambiaron políticas RLS, permisos, tablas ni datos. Las conversaciones de capítulos bloqueados siguen sin mostrar sus autoras ni contenidos.

## Verificación

- Suite frontend completa: **122 pruebas aprobadas, 0 fallos**.
- ESLint de componentes, API y pruebas del cambio: correcto.
- `git diff --check`: correcto.
- Builds local y de producción: correctos, con el aviso ya existente de chunks grandes.
- En producción se comprobaron también los redirects `/index.php?profile=...` y `/librelula/index.php?book=...`: devuelven 307 y conservan sus parámetros de perfil/libro.
- Navegador integrado con sesión real: en Inicio, el avatar de kis y su nombre abren ambos el mismo perfil de kis, no el perfil propio. Se comprobaron nombre del perfil y lecturas renderizadas tras cada navegación. No se editaron datos para estas pruebas.
- Pruebas automáticas verifican destinos, callbacks, identificadores legados, modificadores de teclado, falta de permisos, controles separados y protección de spoilers. No equivalen a recorrer manualmente cada caso en producción.

## Paquete de despliegue conservado

Build preparado en `rust/.local/profile-links-prod/` y paquete estático Build Output API en `rust/.local/profile-links-release/.vercel/output/`. Manifest con SHA-256 en `rust/.local/profile-links-release-manifest.json`.

El build público se compiló con `VITE_RUST_CATALOG_FILTERS=false`: conserva la consulta original a Supabase y no requiere un servidor Rust todavía no publicado. La migración completa a Rust sigue siendo un trabajo separado y pendiente. Solo el build local de prueba conserva activados los filtros Rust. No se leyeron `.env` ni se imprimieron claves.

## Cierre y límites

La publicación se realizó con el paquete estático precompilado, sin tocar datos ni ejecutar migraciones. No se hizo commit, push ni merge: el código fuente del cambio sigue guardado localmente en `feat/profile-links-everywhere`. Antes de un futuro despliegue desde GitHub, sincronizar estas modificaciones por un flujo autorizado para no reemplazarlas accidentalmente con la versión anterior.

Evidencia: `.local/profile-links-release-state.json`, `.local/profile-links-release-manifest.json` y `.local/profile-links-production-verification.json`. La migración completa a Rust no está publicada ni se considera terminada por este cambio de navegación.
