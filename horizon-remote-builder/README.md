# Horizon Remote Native Mod Builder

Constructor remoto para mods nativos de Horizon PC. La compilación pesada se ejecutará en runners de GitHub Actions; el equipo local solo prepara el proyecto y descarga el resultado.

## Estado actual

- Se añadió un parche versionado sobre Horizon upstream que incorpora `horizon-launcher native-build FOLDER --client-output DIR`.
- El exportador reutiliza el pipeline nativo de Horizon con `Target::Client` y exporta la carpeta completa de la versión: ejecutable, recursos, runtime y metadatos.
- Hay un workflow que aplica el parche y ejecuta `cargo check` sobre el launcher.
- **Todavía no está validado por una ejecución de GitHub Actions y todavía no hay un workflow que compile un mod real y publique el cliente.**

## Referencias

- Upstream: https://github.com/horizon-rust/horizon
- Fork de referencia: https://github.com/arismoko/horizon
- Mods oficiales: https://github.com/horizon-rust/horizon-mods
- [Documentación de mods nativos](https://arismoko.github.io/horizon/how-to/native-mods.html)
- [Issue de herramienta de build independiente](https://github.com/horizon-rust/horizon/issues/11671)
- [Issue de builds precompiladas](https://github.com/horizon-rust/horizon/issues/11859)

El workflow obtiene Horizon desde una revisión fijada; no mantenemos una copia manual del launcher que pueda quedar desactualizada.

## Cómo debe funcionar

1. Recibir una carpeta de mods nativos y una versión base de Horizon.
2. Identificar los formatos por manifiesto y estructura, no solo por extensión.
3. Revisar compatibilidad, dependencias y pasos post-build.
4. Compilar en un runner Windows x64 temporal.
5. Exportar la carpeta completa del cliente sin modificar una instancia.
6. Generar hashes SHA-256 y un manifiesto de procedencia.
7. Entregar un artefacto descargable e instalable.

## Formatos

No son intercambiables:

- Los proyectos nativos actuales pueden contener `horizon-mod.toml` (sección `[native]`), `Cargo.toml` y `src/`.
- `.hmod` puede incluir contenido y/o componentes nativos o WASM; hay que inspeccionar su manifiesto.
- `.hnmod` es el formato legacy de mixins nativos y usa su pipeline específico.
- `cargo horizon-mod build` empaqueta contenido; no sustituye la compilación del cliente nativo.

El pipeline nativo ejecuta código de los mods con los permisos del runner. Por eso la compilación debe ser manual, aislada, sin secretos y con permisos mínimos. Nunca se debe ejecutar código nativo de un pull request no confiable con secretos disponibles.

## Requisito pendiente para la compilación remota

El pipeline de Horizon exige una versión base instalada y preparada. El runner necesitará obtener esa base de forma legítima y reproducible; no se deben redistribuir archivos del juego ni fingir que un checkout del código fuente equivale a una instalación preparada.
