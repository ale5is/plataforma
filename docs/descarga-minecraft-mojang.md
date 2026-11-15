# Descarga de Minecraft desde Mojang

El launcher descarga automáticamente Minecraft Java Edition 26.3 desde los servidores oficiales de Mojang y prepara los recursos de Horizon. **No exige iniciar sesión con Microsoft ni comprobar la propiedad de Java Edition para descargar los archivos.**

Esto no convierte Minecraft en software libre ni concede una licencia: cada usuario sigue siendo responsable de tener derecho a usar su copia de Minecraft Java Edition. El launcher no incluye ni redistribuye los archivos del juego.

## Cómo funciona

1. El usuario pulsa **Download and prepare**.
2. El launcher lee el manifiesto y el JSON de la versión fijada por Horizon.
3. Descarga el JAR del cliente, las bibliotecas correspondientes al sistema, el índice de assets y los recursos.
4. Comprueba tamaño y SHA-1 con los valores publicados por Mojang. Esta verificación de integridad no es una verificación de cuenta.
5. Descarga el runtime de Java desde los servidores de Mojang si el preparador lo necesita y no hay uno compatible instalado.
6. Ejecuta el preparador de Horizon con los archivos descargados.

La descarga puede cancelarse y reanudarse: los archivos completos se conservan y los archivos incompletos o dañados se vuelven a descargar.

## Servidores de descarga

No se usa un mirror ni un servidor de terceros:

| Contenido | Host oficial |
|---|---|
| Lista y metadatos de versiones | `piston-meta.mojang.com` |
| JSON y JAR del cliente | `piston-data.mojang.com` |
| Bibliotecas Java | `libraries.minecraft.net` |
| Índice y objetos de assets | `resources.download.minecraft.net` |
| Runtime Java | `launchermeta.mojang.com` y los hosts indicados por el manifiesto de Mojang |

Los archivos se guardan en la carpeta de datos del launcher, dentro de `minecraft/`, respetando la estructura oficial (`versions/`, `libraries/`, `assets/`, `runtime/`). No se empaquetan dentro del instalador ni se suben al repositorio.

## Cuenta Microsoft

La descarga de los archivos y la preparación local no requieren Client ID, login, Xbox Live ni una consulta de entitlements. Microsoft sigue siendo necesario para iniciar sesión en servidores que usan autenticación online. El modo offline y los servidores offline/LAN dependen de las opciones y capacidades del juego.

No se debe confundir:
- **Autenticación/propiedad:** identifica una cuenta y consulta si posee Java Edition. El flujo de descarga de este fork no lo exige.
- **Integridad:** comprueba que cada archivo coincide con el tamaño y SHA-1 publicados por Mojang. Se conserva para evitar instalaciones corruptas.

## Archivos de implementación

- `launcher/src/mojang.rs`: descarga paralela, comprobación de integridad, assets, runtime Java, cancelación y reanudación.
- `launcher/src/sources.rs`: manifiestos fijados, descarga verificada y resolución de instalaciones locales.
- `launcher/src/backend.rs`: descarga directa desde Mojang y conexión con el preparador.
- `launcher/src/main.rs`: acción **Download and prepare** disponible sin iniciar sesión.

Los archivos del juego pertenecen a Mojang/Microsoft y se descargan directamente desde sus servidores para el usuario. Este repositorio no contiene JARs, bibliotecas ni assets de Minecraft.
