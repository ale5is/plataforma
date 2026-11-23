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


## Primer port selectivo de rendimiento: D3D12 (Windows)

Se portó de forma aislada el arreglo upstream de Horizon commit `f3710195` (22/11, `bug(rendering): DX12 texture uploads stop leaking intermediate buffers`), sin sustituir el cliente ni actualizar el workspace completo.

Cambios aplicados:

- `third_party/wgpu-hal/src/dx12/command.rs`: al reiniciar el encoder, se recuperan las asignaciones de los buffers intermedios de copias de textura mediante `DeviceAllocationContext::free_resource`, en lugar de descartar solo los recursos.
- `crates/horizon-client-render/src/gfx/upload.rs`: la reserva del offset de staging para copias buffer-a-textura usa alineación de colocación de 512 bytes, manteniendo el padding de filas de wgpu por separado.
- `Cargo.toml` y `THIRD_PARTY_NOTICES.md`: se documenta el arreglo en el wgpu-hal vendorizado.

**Por qué se eligió primero:** es una corrección localizada en la ruta DX12 y en el código de subida de texturas, no requiere incorporar los nuevos crates de gameplay/mod runtime de la Nightly. Es pertinente para Windows y puede evitar crecimiento de memoria por asignaciones intermedias que no se liberaban correctamente.

**Límites de verificación:** el cambio está portado en el código, pero todavía no se ha ejecutado `cargo check`, la compilación Windows x64, pruebas gráficas ni una sesión de juego en el equipo Ryzen 5 5600G. No se atribuye una mejora de FPS ni una reducción medida de RAM a PavoHorizon hasta realizar benchmarks antes/después. El commit upstream describe la corrección; no es una medición de esta rama.


## Optimización selectiva de consultas de oclusión

Se portó de forma acotada una parte del commit upstream `cb213235` (`perf(render): contiguous ColumnSlab and zero-alloc scratch in cave occlusion graph`): `Graph::contains` consulta ahora el bitset compacto `bits` mediante `is_reached`, en vez de leer el byte correspondiente en `directions`. El bitset ya se mantiene sincronizado por `set_reached`; no se cambió el algoritmo de recorrido ni el almacenamiento de columnas.

Se dejó fuera deliberadamente la reestructuración completa de `Columns`/ `ColumnSlab`, la cuadrícula toroidal y los buffers de búsqueda reutilizables. Esa parte modifica muchas rutas de inserción, eliminación, colisiones y búsqueda, y requiere portar sus pruebas diferenciales e invariantes como un bloque independiente.

**Verificación pendiente:** el cambio está guardado en esta rama, pero aún requiere `cargo test --locked -p horizon-client-render --lib` y `cargo check --locked -p horizon-client --bin horizon-client` en Windows antes de considerarse validado. No se atribuye una mejora medida de FPS a PavoHorizon.

## Siguiente orden de integración

1. Ejecutar **Actions → Verify PavoHorizon render port (Windows)**. La workflow nueva comprueba el cliente Windows x64 con `cargo check` y ejecuta los tests de `horizon-client-render`.
2. Revisar cualquier fallo de compilación antes de portar otro bloque.
3. Validar el comportamiento de liberación de recursos en D3D12 y comparar memoria/FPS antes y después en el mismo escenario.
4. Portar después mejoras de HUD y renderizado por separado, midiendo cada grupo y sin mezclar todavía la reestructuración completa de gameplay/mod runtime.


## Estado de CI observado

La workflow `Verify PavoHorizon render port (Windows)` se activó en el commit `9e7e4f2`, pero el job terminó en `failure` aproximadamente cuatro segundos después de iniciarse y GitHub no expuso pasos ejecutados ni logs descargables desde la conexión disponible. Por eso el resultado **no permite concluir que el código haya fallado al compilar**; tampoco permite considerar la compilación aprobada. Hay que revisar la anotación del check en GitHub Actions para conocer la causa del fallo de ejecución y, cuando el runner esté disponible, repetir la validación.
