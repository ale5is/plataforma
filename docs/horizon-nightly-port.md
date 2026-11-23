# Port de Horizon Nightly a PavoHorizon

La workflow `.github/workflows/game.yml` sigue el método de `gerdaroot/Horizon-Offline-Launcher` para Windows x64:

1. Descarga el paquete Windows de la release upstream seleccionada (por defecto, `nightly-2026-11-22`).
2. Compila `horizon-client.exe` desde el código de este fork.
3. Sustituye solamente `horizon-client.exe` dentro del paquete upstream.
4. Publica el paquete resultante como artefacto de GitHub Actions `PavoHorizon-Windows-x64`.

## Por qué queda como artefacto y no como release automática

`ale5is/plataforma` es un repositorio privado. El launcher consulta las releases sin credenciales de usuario y descarga los assets desde sus URL públicas; por eso no puede leer una release alojada en este repositorio privado. Tampoco tenemos permisos de escritura en `gerdaroot/Horizon-Offline-Launcher` para publicar allí la build.

Por esa razón esta rama conserva `REPO = gerdaroot/Horizon-Offline-Launcher` y no cambia el canal público del launcher por una URL privada. No se debe publicar una release aquí y asumir que el launcher podrá descargarla.

## Ejecutar la compilación

En GitHub:
1. Abrir **Actions → Build PavoHorizon from a Horizon Nightly**.
2. Elegir **Run workflow**.
3. Dejar `upstream = nightly-2026-11-22`.
4. Esperar a que terminen los jobs.
5. Descargar el artefacto `PavoHorizon-Windows-x64`, que contiene `horizon-windows-x64.zip`.

La compilación del cliente y el paquete resultante deben validarse en Windows antes de reemplazar una versión instalada. Esta workflow no publica una release ni cambia automáticamente la versión que el launcher ofrece.

## Alcance de esta primera adaptación

La compilación usa el código de cliente que ya existe en esta rama y lo coloca dentro del paquete de archivos upstream del 22/11. **No hace un merge automático de todos los cambios de código fuente de Horizon entre la base de este fork y el 22/11.** Si la API interna del cliente cambió en ese intervalo, la compilación o el arranque pueden fallar; por eso el artefacto debe pasar CI y una prueba real de inicio antes de considerarse compatible.
