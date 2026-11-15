# Compilador remoto de mods nativos de Horizon

Este flujo permite compilar mods nativos de Horizon en un runner Windows x64 de GitHub Actions, en vez de consumir CPU, RAM y disco de la PC local. La compilación se solicita desde PowerShell y el resultado vuelve cifrado para que solo la PC que inició la solicitud pueda descifrarlo.

## Cómo funciona

1. `Upload-And-Build.ps1` reúne uno o varios mods, crea `mods.zip`, genera una clave RSA temporal y crea un borrador privado de Release.
2. Sube el paquete al borrador y guarda una solicitud en `horizon-remote-builder/requests/`. El commit de esa solicitud dispara GitHub Actions.
3. El runner Windows x64 descarga la solicitud y el paquete con un token de solo lectura, prepara la versión base y compila mediante el comando nativo que ya trae el launcher.
4. El launcher necesita consultar GitHub para resolver commits fijados por los mods. El token de solo lectura queda únicamente en el proceso confiable del launcher; un parche auditado agrega `HORIZON_GITHUB_TOKEN` a la lista de variables que `rust_toolchain::command` elimina al crear los procesos Cargo. Así no llega a `build.rs`, macros procedurales ni otros procesos del mod. `GITHUB_TOKEN`, `GH_TOKEN` y los tokens de Actions se eliminan antes de iniciar `native-build`.
5. El runner valida el ejecutable PE x64, `native-mods.json` y los archivos `native-data`. Luego cifra el payload con AES-256-GCM y protege la clave AES con la clave pública RSA enviada en la solicitud.
6. Un job separado, con permiso de escritura, adjunta el archivo cifrado al borrador privado y elimina `mods.zip` y el JSON de solicitud.
7. PowerShell descarga el resultado cifrado, lo descifra localmente usando la clave privada que mantuvo en memoria y ejecuta `Install-RemoteNativeBuild.ps1`. El instalador copia los recursos base locales, coloca el ejecutable y los datos nativos compilados, verifica hashes y selecciona la instancia indicada.

El runner nunca recibe la clave privada. El payload publicado en el borrador está cifrado; el borrador no se publica.

## Formatos admitidos

- **`.hnmod`**: paquete nativo de Horizon; se acepta para compilación.
- **`.hmod` con código nativo**: se acepta si contiene `horizon-native.json` y las fuentes `mixins/<id>/horizon-mixin.toml`.
- **`.hmod` solo de contenido**: no se compila. El desempaquetador lo rechaza porque no contiene manifiesto nativo.
- **Carpeta de fuentes**: se acepta si contiene `horizon-mixin.toml` o la estructura nativa desempaquetada que reconoce el launcher.

No todo archivo .hmod es código compilable. El criterio es que el paquete tenga el manifiesto nativo y las fuentes de mixins que requiere Horizon. Los datos del mod deben estar bajo `mixins/<id>/data`; el compilador los exporta como `native-data/<id>` y el importador los integra en la versión local.

### Límites de carga

- ZIP de subida: 32 MiB.
- Cada paquete anidado: hasta 160 MiB descomprimido.
- Total descomprimido de todos los paquetes: 512 MiB.
- Máximo 32 paquetes; los ZIP también tienen límites de entradas para evitar archivos maliciosos o desproporcionados.

## Uso desde Windows

Abrí PowerShell 7 en la carpeta del repositorio y ejecutá:

```powershell
pwsh -ExecutionPolicy Bypass -File .\horizon-remote-builder\scripts\Upload-And-Build.ps1 -Mods "C:\Mods\mi-mod.hnmod" -Profile performance -BaseVersion latest -LauncherExe "C:\ruta\horizon-launcher.exe"
```

`-Mods` admite varias rutas, archivos .hnmod, .hmod nativos o carpetas de fuentes. Para una carpeta:

```powershell
pwsh -ExecutionPolicy Bypass -File .\horizon-remote-builder\scripts\Upload-And-Build.ps1 -Mods "C:\Mods\MiMod" -Profile performance -BaseVersion latest
```

El uploader omite carpetas generadas como `.git`, `.vs`, `target`, `bin`, `obj` y `node_modules`. Para varios mods, usá varios paquetes `.hnmod`/`.hmod` o una carpeta padre con una subcarpeta por mod; no mezcles un bundle con manifiesto en la raíz con paquetes anidados en la misma subida.

Parámetros principales:

- `-Profile`: `performance`, `dev` o `release`.
- `-BaseVersion`: `latest`, `nightly` o una versión `v...`.
- `-Instance`: instancia local que recibirá la build; por defecto `horizon`.
- `-LauncherHome`: carpeta de datos del launcher. Por defecto usa `HORIZON_LAUNCHER_HOME` si está definido; si no, detecta la ruta configurada en `%APPDATA%\horizon-launcher-location\location.json` (o en `HORIZON_LAUNCHER_LOCATION_FILE`); si no hay una ubicación válida, usa `%APPDATA%\horizon-launcher`.
- `-LauncherExe`: opcional; se necesita si el instalador debe instalar/preparar localmente la versión base.

El script pide un Fine-grained Personal Access Token para este repositorio. Permisos necesarios:

- Contents: Read and write
- Actions: Read

El token no se guarda en el repositorio ni se envía al runner como token personal. El workflow usa su propio `GITHUB_TOKEN` de solo lectura durante la compilación y un token de escritura únicamente en el job posterior de publicación.

El script espera a que termine Actions (el job tiene un límite de 120 minutos), descifra el resultado y lo instala. El ZIP descifrado queda en la carpeta de salida indicada por `-OutputDirectory` (por defecto `remote-native-build`).

## Descarga y preparación de Minecraft

El runner usa el descargador público de Mojang incorporado en `main`, fijado en el commit `8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f`. La preparación de los archivos del juego no requiere iniciar sesión con Microsoft. Los archivos se siguen verificando con tamaño y SHA-1 publicados por Mojang.

La compilación de mods sigue siendo la del propio launcher: `native-build`, `horizon-mixins` y el toolchain nativo administrado por Horizon. No se sustituye por un compilador inventado ni por otro fork con una API distinta.

El flujo remoto respeta los pins de Horizon y de `horizon-mixins`: no fuerza `--allow-version-mismatch` ni `--ignore-pins`. Si un mod exige otra revisión, elegí `-BaseVersion` compatible; el compilador debe detenerse antes de producir una build potencialmente incompatible.

## Recursos del runner

El workflow usa `windows-latest` x64. Solo conserva el registro de dependencias Cargo y el `target` del launcher, y guarda esa caché antes de ejecutar código de mods. No guarda ni comparte `native/target`, fuentes de mods ni binarios compilados por mods; el toolchain nativo administrado por Horizon se prepara en cada runner. El job limpia herramientas preinstaladas que no necesita y mide el espacio libre en el volumen real de `RUNNER_TEMP`.

Como este repositorio es privado, `windows-latest` usa el runner estándar de **2 CPU, 8 GB RAM y 14 GB SSD**. Eso probablemente compile más lento que tu Ryzen 5 5600G: la ventaja es que la PC débil que recibirá el cliente no compila nada. Si el build supera el espacio disponible, el job fallará y mostrará el espacio libre; no se debe presentar una build incompleta como exitosa. Los runners administrados más grandes requieren GitHub Team/Enterprise Cloud; la alternativa es un runner Windows propio. [Especificaciones oficiales de GitHub](https://docs.github.com/en/actions/reference/runners/github-hosted-runners#standard-github-hosted-runners-for-private-repositories).

## Seguridad y límites

- Los mods nativos ejecutan código y build scripts. Solo subí mods cuyo código confíes.
- El runner es efímero y el job de compilación no tiene permisos de escritura en el repositorio.
- El token de API permanece solo en el proceso del launcher y se elimina del entorno de los procesos Cargo mediante `patches/scrub-horizon-github-token.patch`; el script lo elimina también del proceso padre al terminar.
- El resultado se cifra con AES-GCM y la clave se protege con RSA-OAEP-SHA256. La clave privada se mantiene en el proceso PowerShell local.
- El borrador de Release no se publica y se elimina después de instalar o cuando falla la solicitud. El JSON pequeño de `requests/` se conserva como registro privado; solo contiene metadatos y una clave pública, nunca la clave privada ni el paquete del mod.
- El instalador local no sobrescribe una versión existente y comprueba el ejecutable, los metadatos, los recursos y cada archivo nativo con SHA-256.

## Prueba de humo

El smoke se dispara actualizando `horizon-remote-builder/requests/smoke.json` con el mensaje de commit exacto `Start remote builder smoke test`. Ese modo compila el fixture mínimo `fixtures/noop_mod`; no crea un Release privado ni publica un artefacto. Sirve para verificar el runner, toolchain, descarga de base, `native-build` y exportación antes de usar mods reales.

## Estado actual

- [x] Flujo de solicitud privada, Release temporal y respuesta cifrada.
- [x] Importador local del resultado remoto.
- [ ] Revalidar la sintaxis de PowerShell y Python tras los últimos cambios del importador.
- [x] Fuente del launcher fijada al commit `8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f` y parche de aislamiento de token registrado por SHA-256.
- [x] Medición de disco en el volumen usado por el build.
- [x] Aceptar .hnmod y .hmod con manifiesto nativo; rechazar .hmod solo de contenido.
- [ ] Ejecutar y completar la prueba de humo Windows x64.
- [ ] Probar una subida real de .hnmod y otra de .hmod nativo.
- [ ] Verificar el arranque del cliente importado en la PC local.

Workflow de compilación: https://github.com/ale5is/plataforma/actions/workflows/remote-native-build.yml

Workflow de validación ligera: https://github.com/ale5is/plataforma/actions/workflows/remote-builder-validation.yml
