# Horizon Remote Native Mod Builder

Compilador remoto experimental para los mods nativos del launcher de este repositorio. La PC local no compila Horizon: envía un proyecto o paquete y recibe una carpeta de cliente Windows x64 ya compilada.

## Fuente exacta

- Launcher: https://github.com/ale5is/plataforma
- Rama de código fijada: \`main\`
- Commit fijado: \`8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f\`
- Pipeline nativo: \`launcher/src/native_mods.rs\`
- Toolchain administrado por Horizon: Rust 1.99.1 y WinLibs fijado por SHA-256 en \`launcher/src/rust_toolchain.rs\`

No se compila contra \`arismoko/horizon\`: ese fork tiene otra API y otro formato de mods. Este builder usa el mismo pipeline que ya tiene el launcher de \`main\`.

## Formatos que acepta el compilador actual

- **\`.hnmod\`**: paquete nativo de Horizon. Se desempaqueta y se valida mediante \`horizon-native.json\` y \`mixins/<id>/\`.
- **\`.hmod\` con código nativo**: también puede compilarse si contiene \`horizon-native.json\` y sus fuentes nativas. El formato puede incluir además contenido.
- **\`.hmod\` solo de contenido**: no se compila; sus recursos se instalan como contenido.
- **Carpeta nativa sin empaquetar**: debe contener \`horizon-mixin.toml\` o la estructura \`horizon-native.json\` + \`mixins/<id>/\`.

El compilador usa \`horizon-mixins\` para aplicar los mixins a la revisión de Horizon fijada por los mods y compila el cliente completo. No es solo un empaquetador ni un compilador de una DLL aislada.

## Qué agrega la rama

El script \`scripts/apply_remote_patches.py\` adapta el commit fijado y añade:

- \`horizon-launcher native-build FOLDER --client-output DIR\`.
- Usa el mismo pipeline que el botón de compilación de una instancia, pero no cambia ninguna instancia.
- Exporta el directorio completo del cliente: ejecutable, recursos de la versión base, datos de los mods y metadatos.
- Escribe \`remote-build.json\` con versión, base, perfil y arquitectura.

La descarga de Minecraft para preparar el runner usa el descargador público de Mojang ya incorporado en \`main\`; no requiere iniciar sesión con Microsoft. La verificación de tamaño y SHA-1 se mantiene.

## Cómo funcionará el servicio remoto

1. GitHub Actions arranca un runner Windows x64 temporal.
2. Compila el launcher modificado.
3. Instala y prepara una versión base de Horizon/Minecraft.
4. Desempaqueta y valida el \`.hnmod\` o \`.hmod\` nativo.
5. Ejecuta \`native-build\` con el perfil elegido y compila Horizon con los mods.
6. Empaqueta la carpeta completa, genera SHA-256 y publica el artefacto.
7. Un instalador PowerShell copia la carpeta a \`%APPDATA%\\horizon-launcher\\versions\\<tag>\\\`, sin sobrescribir una versión existente.

El runner es Windows x64 para que el ejecutable resultante coincida con la PC de destino. La compilación nativa puede tardar bastante: el launcher descarga Rust/WinLibs y Horizon compila su código desde la revisión fijada por los mods. El objetivo es trasladar ese consumo de CPU, RAM y disco fuera de la PC local, no prometer que el tiempo de pared siempre será menor.

## Límite del runner gratuito

El repositorio es público, por lo que los runners estándar de GitHub Actions son gratuitos para este proyecto. El runner Windows estándar tiene 4 CPU, 16 GB de RAM y 14 GB de SSD. El espacio en disco es el riesgo principal: el caché nativo de Horizon permite hasta 30 GiB, aunque una compilación limpia individual puede ocupar menos. El workflow medirá el espacio, limpiará herramientas preinstaladas que no necesita y fallará con un diagnóstico si no alcanza.

Los runners Windows más grandes (por ejemplo 150 GB de SSD) requieren GitHub Team o Enterprise Cloud; no se asumen disponibles en una cuenta Free. Referencias: [runner estándar](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job) y [larger runners](https://docs.github.com/en/actions/reference/runners/larger-runners).

## Seguridad

Los mods nativos no están aislados: su código y posibles build scripts se ejecutan con los permisos del proceso de compilación. Por eso los jobs serán manuales, en runners efímeros, con \`contents: read\`, sin secretos y sin credenciales persistidas en el checkout del mod. No se compartirán cachés mutables entre mods no confiables. El usuario debe leer y confiar en el código antes de compilarlo.

## Estado

- [x] Confirmar que el launcher de \`main\` usa \`horizon-mixins\` y acepta \`.hnmod\` / \`.hmod\` con código nativo.
- [x] Confirmar que la descarga pública de Mojang ya está implementada en \`main\`.
- [x] Añadir el parcheador para exportar el target cliente sin modificar instancias.
- [x] Añadir la validación Windows del launcher parcheado.
- [ ] Pasar \`cargo fmt\` y \`cargo check\` en el commit fijado.
- [ ] Compilar un paquete de prueba pequeño (\`coords-hud\`) en Windows x64.
- [ ] Publicar el artefacto completo con \`remote-build.json\` y SHA-256.
- [ ] Probar el instalador local y arrancar el cliente con el mod.
- [ ] Añadir entrada genérica por repositorio público y paquete local subido a un repositorio.

La validación está en [GitHub Actions](https://github.com/ale5is/plataforma/actions). Hasta que el workflow termine en verde, no se considera compilado.
