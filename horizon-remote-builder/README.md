# Horizon Remote Native Mod Builder

Compilador remoto para **mods nativos de Horizon PC**. La PC local solo empaqueta y sube el mod; GitHub Actions compila el cliente Windows x64. Después el script local importa el resultado en la instalación de Horizon.

## Qué compila

El formato de este proyecto distingue:

- **`.hnmod`**: mod nativo. Contiene un `horizon-native.json` y bundles `mixins/<id>/horizon-mixin.toml`; se compila con `horizon-mixins`.
- **Carpeta nativa sin empaquetar**: contiene `horizon-mixin.toml`, o `horizon-native.json` con su carpeta `mixins/<id>/`.
- **`.hmod`**: mod de contenido (datos y assets: bloques, ítems, recetas, modelos, texturas, etc.). No contiene código nativo y no se compila. Se instala como contenido.

La referencia está en [docs/mods.md](https://github.com/ale5is/plataforma/blob/main/docs/mods.md) y [docs/native-mods.md](https://github.com/ale5is/plataforma/blob/main/docs/native-mods.md).

## Cómo compila realmente Horizon

El builder no inventa otro compilador ni copia el pipeline Android de Starling. Usa el comando que ya trae el launcher de esta rama:

```powershell
horizon-launcher native-build FOLDER --trust-native-code --profile performance
```

Ese pipeline descarga la revisión de Horizon que fijan los mods (o usa la versión base si no hay pin), aplica los mixins, prepara el toolchain Rust/MinGW administrado por Horizon y compila el **cliente completo** con los mods. Por eso el trabajo pesado ocurre en el runner, no en la PC de destino.

Starling ejecuta su compilación nativa en el propio dispositivo Android y su toolchain apunta a Android/ARM64; no es un servicio remoto ni produce un cliente Windows. Este builder remoto reutiliza el pipeline nativo de Horizon para el target Windows x64.

## Flujo completo

1. `Upload-And-Build.ps1` recibe uno o varios `.hnmod` o una carpeta de fuentes nativas.
2. Crea una release temporal en borrador y sube el ZIP de entrada. La release es privada mientras está en borrador.
3. Genera una clave RSA local. Solo la clave pública se envía al runner.
4. Crea una solicitud en esta rama; ese commit dispara el workflow.
5. Un runner Windows x64 instala y prepara la versión base descargando los archivos públicos de Mojang, sin login Microsoft.
6. El runner valida y desempaqueta los mods y ejecuta `native-build`.
7. Se exportan únicamente `horizon-client.exe`, `native-mods.json`, `native-data/` y un manifiesto con hashes. No se suben assets, bibliotecas ni archivos de Minecraft.
8. El resultado se cifra con AES-256-GCM y la clave AES se envuelve con RSA-OAEP-SHA256. El job de publicación adjunta el archivo cifrado a la release temporal.
9. El script local descarga y descifra el resultado, comprueba SHA-256 y copia la versión base local preparada para crear una versión nativa nueva. Después actualiza el metadato de la instancia.

El output se cifra como defensa en profundidad. El repositorio es privado, la release temporal permanece en borrador y el artefacto de Actions contiene solo el archivo cifrado. Los logs de compilación se filtran para no mostrar fragmentos de código del mod.

## Uso

Requisitos: Windows 10/11 x64, PowerShell 7.4+, conexión a Internet y un fine-grained GitHub token limitado a este repositorio con permisos **Contents: read/write** y **Actions: read**.

Desde esta carpeta:

```powershell
pwsh -File .\scripts\Upload-And-Build.ps1 -Mods "C:\Mods\mi-mod.hnmod"
```

También acepta una carpeta con `horizon-mixin.toml` o una carpeta que contenga varias carpetas de mods nativos:

```powershell
pwsh -File .\scripts\Upload-And-Build.ps1 -Mods "C:\Mods\mi-mod"
```

Parámetros útiles:

- `-BaseVersion latest`: usa la última versión estable instalada por el launcher del runner.
- `-BaseVersion vX.Y.Z`: fija una release concreta.
- `-Profile performance|dev|release`: perfil de compilación; predeterminado `performance`.
- `-Instance horizon`: instancia local a la que se asigna la build; `horizon` es la predeterminada.
- `-LauncherHome "C:\ruta\horizon-launcher"`: carpeta de datos del launcher si se personalizó.
- `-LauncherExe "C:\ruta\horizon-launcher.exe"`: permite instalar/preparar automáticamente la versión base local si falta.

El script pide el token de GitHub de forma segura si no está definido en `GH_TOKEN`. No lo guarda en archivos ni lo envía al runner.

## Seguridad

Los mods nativos ejecutan código con los permisos del proceso de compilación. El runner es efímero, no recibe secretos de usuario, elimina el token de lectura antes de ejecutar `native-build`, y no conserva cachés de los binarios compilados ni del código de mods. Solo se cachean toolchains y dependencias públicas.

**No envíes mods cuyo código no hayas revisado y en el que no confíes.** Un mod nativo puede ejecutar acciones arbitrarias durante su compilación. Los logs se redactan, pero el código del mod se ejecuta en el runner y tiene acceso a la red.

## Límites actuales

- Solo cliente **Windows x64**. No genera Android, Linux ni ARM64.
- La primera compilación instala el launcher, prepara la base y descarga Rust/MinGW y dependencias. Puede tardar bastante.
- El runner Windows estándar para este repositorio privado tiene 2 CPU, 8 GB RAM y 14 GB SSD. El espacio disponible es el límite que hay que medir: el caché nativo de Horizon tiene un límite de limpieza posterior de 30 GiB, no un tope de espacio máximo durante la compilación. Si el build supera el SSD disponible, el workflow fallará; no se debe presentar como compilado.
- Se cachean el toolchain administrado, Cargo y el target del launcher. No se cachea el target nativo de mods porque podría filtrar código entre solicitudes.

## Estado de verificación

- [x] Revisado el pipeline nativo real del launcher y el formato `.hnmod`.
- [x] Separado el flujo Android de Starling del target Windows x64.
- [x] Añadido el extractor con límites y protección contra ZIP traversal y symlinks.
- [x] Añadido el runner Windows y la preparación de la base desde Mojang sin login.
- [x] Añadido cifrado del artefacto y un importador local que conserva los recursos Minecraft locales.
- [ ] Pasar el smoke test de compilación Windows x64.
- [ ] Compilar un `.hnmod` real y verificar el arranque del cliente importado.

Hasta que los dos últimos pasos estén verificados, el compilador se considera experimental.