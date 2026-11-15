# Descarga de Minecraft desde Mojang

Este launcher conserva el modo offline de Horizon Offline Launcher, pero también incorpora la descarga oficial de Minecraft 26.3 para quien tenga una cuenta Microsoft propietaria de Java Edition.

## Cómo funciona

El flujo es el mismo que usa Starling:

1. El launcher solicita iniciar sesión con Microsoft mediante el flujo de código de dispositivo.
2. Valida la cuenta con Xbox Live y los servicios de Minecraft.
3. Comprueba la propiedad de Java Edition mediante el endpoint de entitlements de Minecraft. No alcanza con iniciar sesión con cualquier cuenta Microsoft.
4. Lee el manifiesto y el JSON de la versión fijada por Horizon.
5. Descarga el cliente, bibliotecas, índice de assets y recursos en el formato de carpetas del launcher oficial.
6. Comprueba el tamaño y SHA-1 publicados por Mojang para cada archivo.
7. Ejecuta el preparador de Horizon sobre esos archivos, igual que cuando se elige una instalación existente.

En la pantalla de preparación aparece **Download and prepare** cuando no se encuentra una instalación local adecuada. Si existe una instalación compatible, se puede elegir entre **From my install** y **Download and prepare**.

## Servidores de descarga

No se usa un mirror ni un servidor de terceros:

| Contenido | Host oficial |
|---|---|
| Lista y metadatos de versiones | `piston-meta.mojang.com` |
| JSON y JAR del cliente | `piston-data.mojang.com` |
| Bibliotecas Java | `libraries.minecraft.net` |
| Índice y objetos de assets | `resources.download.minecraft.net` |
| Runtime Java, cuando hace falta | `launchermeta.mojang.com` y los hosts de runtime indicados por su manifiesto |

Los archivos se guardan en la carpeta de datos del launcher, dentro de `minecraft/`, respetando la estructura oficial (`versions/`, `libraries/`, `assets/`). No se empaquetan dentro del instalador ni se suben al repositorio.

## Verificación, reintentos y cancelación

- El JSON de versión se comprueba contra el SHA-1 fijado por Horizon.
- Los archivos descargados se validan con el tamaño y SHA-1 que publica Mojang.
- Si un archivo ya existe y su hash es correcto, se reutiliza.
- Una descarga cancelada o interrumpida conserva los archivos completos; al repetirla descarga lo que falta.
- Los errores de assets se registran y se reintentan; un asset que sigue fallando puede dejar sonidos o idiomas incompletos, pero no sustituye archivos por contenido sin verificar.
- El preparador no se ejecuta hasta tener los archivos esenciales.

## Configurar el inicio de sesión Microsoft para los builds

El código del launcher admite `HORIZON_MSA_CLIENT_ID` en tiempo de compilación o como variable de entorno al ejecutar. Sin ese identificador, la pantalla de cuenta informa que el inicio de sesión no está configurado y la descarga autenticada no puede empezar.

No se debe reutilizar el identificador de otra aplicación. Hay que registrar una aplicación propia:

1. En Microsoft Entra / Azure Portal, crear una App Registration para **Personal Microsoft accounts only**.
2. Habilitar **Allow public client flows**. El launcher usa device-code flow y no necesita client secret ni redirect URI.
3. Copiar el **Application (client) ID**.
4. Solicitar a Mojang la aprobación del identificador para Minecraft Java mediante [Minecraft App ID Review](https://aka.ms/mce-reviewappid). Sin esa aprobación, el endpoint de autenticación de Minecraft puede rechazar la aplicación.
5. En este repositorio, abrir **Settings → Secrets and variables → Actions → Variables** y crear la variable de repositorio `HORIZON_MSA_CLIENT_ID` con ese GUID.
6. Ejecutar el workflow **Build Horizon Offline Launcher (Windows)**. El workflow inyecta la variable al compilar, y `option_env!` la incorpora al ejecutable.

El Client ID es un identificador público de aplicación, no un secreto. Nunca se debe guardar un client secret en el launcher.

Para una compilación local en PowerShell:

```powershell
$env:HORIZON_MSA_CLIENT_ID = "TU-APPLICATION-CLIENT-ID"
cd launcher
cargo build --release --locked
```

Sin configurar el Client ID, el launcher sigue pudiendo iniciar en modo offline y preparar archivos desde una instalación local compatible. La descarga desde Mojang sí exige una cuenta propietaria y una aplicación aprobada.

## Archivos de implementación

- `launcher/src/mojang.rs`: descarga paralela, validación SHA-1/tamaño, assets, runtime Java, cancelación y reanudación.
- `launcher/src/sources.rs`: manifiestos fijados, descarga verificada y resolución de instalaciones locales.
- `launcher/src/backend.rs`: comprobación de propiedad, carpeta de datos, integración con el preparador y selección entre instalación local y Mojang.
- `launcher/src/account.rs`: autenticación Microsoft/Xbox/Minecraft y comprobación de propiedad.
- `launcher/src/main.rs`: botones de descarga/preparación y estado de la operación.

Los archivos del juego pertenecen a Mojang/Microsoft y se descargan directamente para el usuario. Este repositorio no redistribuye JARs, bibliotecas ni assets.
