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
4. Mantener `allow_unverified_mixed_client = false` para el flujo normal.

La workflow se detiene deliberadamente antes de descargar y compilar si no se confirma el modo experimental. Si se activa `allow_unverified_mixed_client = true`, se permite construir un paquete de diagnóstico no verificado; no debe instalarse como actualización normal.

La workflow no publica una release ni cambia automáticamente la versión que el launcher ofrece.

## Auditoría de compatibilidad del 22/11

Se compararon los manifiestos del workspace y del paquete `horizon-client` de esta rama con los de `horizon-rust/horizon` en `nightly-2026-11-22`. No son la misma base de código:

- El workspace upstream declara Rust `1.95`; esta rama declara `1.85` en el workspace y `1.90` en `horizon-client`.
- El cliente upstream depende de crates que no están en el workspace de esta rama, entre ellos `horizon-game-discovery`, `horizon-hooks`, `horizon-mod-runtime`, `horizon-mod-vocab`, `horizon-gameplay`, `horizon-client-gameplay`, `horizon-engine-slots` y `horizon-java-properties`.
- Esta rama conserva una arquitectura anterior con `horizon-mods` y otras dependencias propias.

Por lo tanto, **reemplazar solamente `horizon-client.exe` no equivale a portar la Nightly 22/11**. El binario de esta rama podría no compartir los contratos internos, recursos o expectativas del paquete upstream. El resultado no se considera compatible hasta integrar los cambios necesarios del cliente y sus crates, compilar en Windows x64 y probar el inicio real.

La workflow ahora es manual y bloquea por defecto la creación del paquete mixto. También registra la fecha y el SHA corto de la release upstream seleccionada, en vez de confundirlos con la fecha y el commit de esta rama.

## Próxima fase del port

1. Identificar el commit base exacto de esta rama respecto de Horizon.
2. Comparar los cambios upstream desde esa base hasta `nightly-2026-11-22`, priorizando workspace, cliente, renderizador, hooks/mod runtime y recursos.
3. Portar los cambios compatibles por grupos pequeños, preservando los cambios PavoHorizon.
4. Ejecutar pruebas y compilación Windows x64; después validar el arranque y la carga de un mundo.
