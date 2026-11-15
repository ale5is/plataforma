# Plan técnico: compilador remoto de mods nativos

## 1. Fuente reproducible

- Compilar el código de \`ale5is/plataforma\` fijado en \`8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f\`.
- No usar \`arismoko/horizon\`: su API nativa es distinta y no genera un build compatible con este launcher.
- El script parcheador debe comprobar el SHA del checkout y fallar si cambia.
- Registrar launcher commit, revisión Horizon, revisión horizon-mixins, tag base, perfil, arquitectura, lista/IDs de mods y SHA-256 de cada entrada y salida.

## 2. Entrada y validación

Formatos:
- \`.hnmod\`: paquete nativo, siempre contiene código nativo.
- \`.hmod\`: paquete de contenido o mixto; solo se compila si incluye \`horizon-native.json\`.
- Carpeta nativa sin empaquetar: \`horizon-mixin.toml\` o \`horizon-native.json\` más \`mixins/<id>/\`.
- Un \`.hmod\` de contenido sin manifiesto nativo se rechaza como entrada de compilación.

El extractor debe limitar archivos y bytes descomprimidos, rechazar rutas absolutas, \`..\`, barras invertidas, enlaces simbólicos, nombres duplicados, archivos especiales y entradas con rutas no permitidas. Después de extraer, el launcher vuelve a validar el paquete con \`horizon_mods::index::native::Bundle::read\` y \`native_mods::bundles\`.

## 3. Pipeline de cliente

1. Runner Windows x64 temporal.
2. Checkout de la fuente fijada y aplicación del adaptador \`--client-output\`.
3. Compilar el launcher con el Rust estable usado por su workflow.
4. Instalar una versión base compatible y prepararla desde Mojang, sin login.
5. Desempaquetar el paquete y comprobar que sus pins/compatibilidad coinciden o que el usuario autorizó \`--allow-version-mismatch\` / \`--ignore-pins\`.
6. Ejecutar el pipeline existente de \`native_mods::pipeline\` con \`Target::Client\`. Este descarga la revisión Horizon que requieren los mods, aplica \`horizon-mixins\`, descarga el Rust portátil 1.99.1 y el linker WinLibs fijado, y compila el cliente.
7. Exportar con el helper de staging/rename existente. El directorio incluye los recursos de la versión base y los datos post-build, no es un overlay vacío.
8. Escribir \`remote-build.json\`, hashes SHA-256 y empaquetar el directorio.
9. Publicar el artefacto temporal y un instalador PowerShell que lo copie a la carpeta versions sin sobrescribir otra build.

## 4. Prueba inicial

Usar \`horizon-rust/horizon-mods/native/coords-hud\` como mod de prueba:
- La registry mantiene su \`compatibility.json\`, \`Cargo.lock\`, \`Cargo.toml\` y fuentes en \`mixins/coords_hud/\`.
- Su script oficial \`native/tools/native.py package coords-hud\` crea el paquete \`.hnmod\`.
- Declara hooks API 1, por lo que es una prueba pequeña que puede seguir la versión base que instala el runner.
- Después de empaquetar, extraer de forma segura y ejecutar \`native-build\` para el cliente.

## 5. Espacio y rendimiento

Runner estándar Windows público: 4 CPU, 16 GB RAM, 14 GB SSD. El límite del SSD se debe medir antes y durante la compilación. Limpiar solo herramientas preinstaladas no necesarias, conservar Visual Studio/MSVC para compilar el launcher y reservar espacio para el checkout, toolchains, Horizon source, Cargo target y runtime exportado.

La configuración nativa de Horizon permite 30 GiB de caché, por lo que una compilación puede superar el espacio del runner estándar. Si ocurre, no ocultar el error ni fingir que el build está listo: informar el uso real y decidir entre reducir el artefacto/caché, usar un runner mayor (Team/Enterprise) o un runner Windows self-hosted. En una cuenta Free no asumir larger runners.

Perfil inicial: \`performance\`, el predeterminado incremental. El runner no comparte caché entre jobs al principio; primero se valida la corrección y el tamaño real. Una caché futura solo se habilita con claves que incluyan commit Horizon, revisión de mixins, perfil y target, y sin mezclar builds de código no confiable.

## 6. Seguridad

- Manual dispatch, no \`pull_request_target\`.
- Runner efímero, permisos mínimos \`contents: read\`.
- Checkout del mod con \`persist-credentials: false\`.
- No pasar secretos ni tokens al paso que ejecuta código nativo.
- Sin caché compartida entre mods de usuarios distintos.
- La autorización de \`--trust-native-code\` es explícita; el usuario debe revisar el código.
- Publicar checksums; no llamar al resultado "firmado" si no existe una firma verificable.

## 7. Criterios de aceptación

1. El parche se aplica solo al SHA fijado y \`cargo fmt --check\` pasa.
2. \`cargo check --locked\` compila el launcher parcheado.
3. El runner instala/prepara la base sin Microsoft login.
4. \`coords-hud\` se empaqueta, extrae y compila como cliente Windows x64.
5. El artefacto incluye el directorio runtime completo, \`remote-build.json\` y SHA-256.
6. El instalador lo copia sin sobrescribir otra versión.
7. El launcher lista la versión y el cliente arranca con el mod.
8. Un \`.hmod\` solo de contenido se rechaza antes de ejecutar código.

## 8. Estado

La validación anterior contra \`arismoko/horizon\` se descarta: era otro pipeline. La rama ahora parchea la fuente real de \`ale5is/plataforma/main\`, que es la que usa \`horizon-mixins\` y los paquetes \`.hnmod\`.
