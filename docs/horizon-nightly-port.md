# Port del launcher y cliente oficiales de Horizon Nightly

La fuente de referencia es exclusivamente el proyecto original [`horizon-rust/horizon`](https://github.com/horizon-rust/horizon): su launcher y su cliente. No se usa `gerdaroot/Horizon-Offline-Launcher` como fuente de código, binarios Nightly ni base de empaquetado.

## Fuente de código del port

- Release: `horizon-rust/horizon` → tag `nightly`.
- Snapshot: `Nightly 2026-12-13`.
- Commit completo: `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`.
- Este es el código original del launcher y cliente que se compara y porta a PavoHorizon.

## Referencia de distribución CI

El empaquetado Windows x64 usa el mismo snapshot oficial, fijado para reproducibilidad:

- Release: `horizon-rust/horizon` → tag `nightly`.
- Build: `Nightly 2026-12-13 · 7ec3f5b`.
- Versión: `nightly-2026-12-13-7ec3f5b`.
- Commit completo: `7ec3f5b46c2cd06bff377e8080bffef3e7edff19`.
- Distribución Windows x64: `horizon-windows-x64.zip`.
- SDK firmado: `sdk.json`.

El commit se fija deliberadamente en `tools/ci/download-reference-client.sh`. Si el canal `nightly` se
mueve, la compilación falla en vez de empaquetar silenciosamente otra versión. Para actualizar el pin
hay que cambiar la versión/commit fijados, comprobar las claves upstream y revisar el SDK antes de
publicar.

## Verificación de la distribución

`tools/ci/download-reference-client.sh` descarga la distribución fijada de empaquetado, `sdk.json`,
`SHA256SUMS`, `SHA256SUMS.sig` y `SHA256SUMS.v2.sig`. Comprueba:

1. Tag, título, fecha y commit exactos de la release oficial.
2. URL, tamaño y SHA-256 que GitHub registra para el ZIP y el SDK.
3. SHA-256 de ambos archivos contra el manifiesto firmado.
4. Firmas de canal y de build (`nightly-<fecha>-<commit>`) contra las claves oficiales fijadas en `crates/horizon-release-sign/upstream-release-keys.txt`.
5. `sdk.json`: schema 1, Minecraft 26.3, fecha/commit exactos y `package_format` válido.

Solo después de superar todas las comprobaciones exporta la ruta del ZIP para el empaquetador. `package-pavohorizon-windows.ps1` exige esa procedencia, conserva los archivos de distribución que no reemplaza y comprueba sus hashes antes y después de crear el ZIP. `PavoHorizon-BUILD.json` registra repositorio, tag, versión, commit y hashes del ZIP/SDK upstream.

## Separación de instalaciones y releases

- El launcher permite importar el Nightly oficial actual como una versión externa independiente. La
  importación verifica firma v2 y SDK firmado; no reemplaza ni selecciona automáticamente la instalación
  PavoHorizon. También se pueden importar builds locales mediante el selector de archivos.
- El paquete publicado sigue siendo el cliente PavoHorizon compilado desde este repositorio. El archivo oficial upstream se usa como distribución base para conservar su layout y archivos auxiliares; se sustituyen los binarios/preparadores que pertenecen a PavoHorizon.
- Las versiones PavoHorizon se publican con tags inmutables `client@MAJOR.MINOR.PATCH`. Las versiones Nightly importadas quedan separadas.
- Cambios del cliente activan la compilación del cliente; cambios exclusivos del launcher no deben compilarlo. Los workflows de ambos componentes permanecen aislados.

## Port selectivo

El port no reemplaza archivos completos del upstream ni descarta las correcciones propias de PavoHorizon. Cada corrección se compara con el código Nightly, se adapta al árbol actual y se valida por separado. Los cambios de controles/HUD que el usuario ya corrigió no se reabren; la hotbar y sus texturas se mantienen intactas.

Correcciones concretas recuperadas de `Nightly 2026-12-13`:

- `crates/horizon-client-render/src/zip.rs`: conserva el recuento autoritativo Zip64 en packs con más de 65.535 entradas; evita truncar el directorio central al normalizar el END de Java. Incluye un fixture con 65.538 entradas y comprobación por apertura desde memoria y archivo.
- `crates/horizon-client/src/game/remote.rs` y `game/server_packs.rs`: una transferencia entre servidores conserva la pila, la cola de descargas y el consentimiento de los packs; un fallo al conectar el destino vuelve a la limpieza normal.
- `launcher/src/native_mods.rs`: al sincronizar fuentes cambiadas para compilar mods nativos, fija su mtime a la hora actual. Evita que Cargo reutilice artefactos antiguos cuando el checkout de origen tiene marcas de tiempo anteriores (#10421).
