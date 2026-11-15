# Plan técnico: compilador remoto de mods nativos

## 1. Pipeline elegido

La fuente de verdad es `ale5is/plataforma/main`, no un fork distinto de Horizon. El builder compila el launcher de esa rama y ejecuta su comando existente:

`horizon-launcher native-build FOLDER --trust-native-code --profile performance --version BASE`

El comando no compila solo un archivo del mod: aplica los mixins de `horizon-mixins` a la revisión de Horizon requerida y construye el cliente completo. El resultado instalado en la carpeta de versiones contiene `horizon-client.exe`, `native-mods.json` y, si existen, datos post-build en `native-data/`.

Starling compila mods en el propio dispositivo Android con un toolchain Android/ARM64; no ofrece este servicio remoto ni genera un cliente Windows. Este builder usa el pipeline nativo de Horizon para Windows x64.

## 2. Formatos de entrada

- `.hnmod`: paquete nativo con `horizon-native.json` y `mixins/<id>/horizon-mixin.toml`.
- Carpeta nativa: `horizon-mixin.toml` en la raíz, o `horizon-native.json` con la carpeta `mixins/<id>/`.
- `.hmod`: paquete de contenido. No se compila porque contiene datos y assets, no código nativo.

El extractor limita el tamaño comprimido y descomprimido, el número de entradas y la cantidad de mods; rechaza rutas absolutas, `..`, barras invertidas, enlaces simbólicos y entradas duplicadas. Después de extraer, el propio launcher vuelve a validar la estructura del mod.

## 3. Runner Windows x64

1. Checkout de esta rama para los scripts y checkout de `main` para el launcher.
2. Compilar el launcher con Rust estable.
3. Restaurar únicamente cachés de toolchain y dependencias públicas: Rust administrado, Cargo y target del launcher.
4. Instalar una versión base de Horizon.
5. Prepararla desde los endpoints públicos de Mojang. La descarga de archivos no requiere login Microsoft; el juego online sigue teniendo sus propios requisitos de autenticación.
6. Ejecutar `native-build` en Windows x64 con `--trust-native-code`, sin tokens ni secretos disponibles para el proceso del mod.
7. Validar que el resultado es PE x64 y que su metadata indica target cliente y la misma base.

El runner Windows estándar para este repositorio privado tiene 2 CPU, 8 GB RAM y 14 GB SSD. La caché nativa de Horizon limpia después de compilar cuando supera 30 GiB; ese límite no evita superar el espacio disponible durante la compilación. El workflow registra el espacio libre antes y después. La prueba real determinará si el target cabe en el runner estándar.

## 4. Artefacto sin redistribuir Minecraft

El artefacto solo contiene:
- `horizon-client.exe`
- `native-mods.json`
- `native-data/` cuando existe
- `build-manifest.json` con versión base, build tag, revisión Horizon, revisión de mixins, perfil, target y SHA-256

No se copian assets, bibliotecas, runtimes ni recursos de Minecraft desde el runner. El importador local verifica hashes, comprueba que la base local está preparada y copia esa base a una versión nativa nueva. Después reemplaza el ejecutable y la metadata y actualiza `instances.json`.

## 5. Privacidad y seguridad

El repositorio es privado. Para no publicar el mod:
- La entrada se sube a una release temporal en borrador.
- El script genera una clave RSA-3072 local; el runner recibe solo la clave pública.
- El output se cifra con AES-256-GCM y RSA-OAEP-SHA256 antes de convertirse en artefacto de Actions.
- Un job separado, que no ejecuta código del mod, publica el cifrado en la release temporal y borra el ZIP de entrada.
- El script local descarga, descifra, verifica y elimina la release temporal.
- El job que ejecuta `native-build` no recibe secretos ni tokens. El token de lectura se elimina del entorno antes de ejecutar el mod.
- Los logs completos no se publican; solo se muestran progreso y errores filtrados.

El código nativo sigue ejecutándose con permisos completos y acceso a la red del runner. Solo se deben compilar mods revisados y confiables.

## 6. Caché

Se cachean solo:
- Toolchain Rust administrado por Horizon.
- Cargo y dependencias públicas.
- Target del launcher.

No se cachea `native/target`, los bundles extraídos ni los ejecutables nativos: pueden contener código privado del mod y no deben compartirse entre solicitudes.

## 7. Pruebas y aceptación

1. Smoke test con un bundle nativo mínimo, sin hooks, para verificar que el runner instala/prepara la base y construye el cliente.
2. Compilar un `.hnmod` real con hooks.
3. Verificar target PE x64, metadata, SHA-256 y ausencia de archivos Minecraft en el artefacto.
4. Importar el resultado sobre una base local preparada.
5. Arrancar Horizon desde la instancia modificada y comprobar que el mod aparece cargado.

El builder no se considera terminado hasta que el paso 5 pase.