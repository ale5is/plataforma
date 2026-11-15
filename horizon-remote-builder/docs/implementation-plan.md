# Plan técnico: compilador remoto de mods nativos

## Arquitectura que se conserva

El proyecto ya tiene un flujo remoto completo; no se reemplaza por un workflow manual que publique builds sin cifrar:

1. PowerShell local prepara un ZIP de mods, genera una clave RSA temporal, crea un draft Release privado y sube `mods.zip`.
2. PowerShell escribe un JSON de solicitud en la rama `horizon-remote-builder`. El commit con mensaje `Queue remote native build <id>` dispara Actions.
3. Un runner Windows x64 descarga el paquete con permisos de lectura, instala/prepara una base y ejecuta el comando `native-build` del launcher.
4. El runner valida la salida y cifra un payload mínimo con AES-256-GCM; la clave AES se cifra con RSA-OAEP-SHA256 usando la clave pública del usuario.
5. Un job separado adjunta el resultado cifrado al draft Release y elimina el paquete de entrada y la solicitud.
6. PowerShell local descarga, descifra en memoria y llama al instalador, que integra el ejecutable y los datos nativos sobre los recursos base locales.

La clave privada RSA no se sube ni se guarda en el repositorio. El runner de compilación no tiene permisos de escritura; el job de publicación no ejecuta código del mod.

## Código relevante

- `scripts/Upload-And-Build.ps1`: crea solicitud, draft Release, clave RSA temporal, sube el paquete, espera Actions, descifra e importa.
- `scripts/run_remote_build.ps1`: instala/prepara base, ejecuta `native-build`, valida PE x64, extrae ejecutable y native-data, crea manifiesto y cifra.
- `scripts/unpack_hnmods.py`: extracción segura de ZIP externo y paquetes nativos anidados.
- `scripts/Install-RemoteNativeBuild.ps1`: valida payload, hashes y base local; copia recursos base, reemplaza el cliente y native-data, actualiza la instancia.
- `.github/workflows/remote-native-build.yml`: workflow de build, publicación privada y limpieza de fallos.
- `fixtures/noop_mod/horizon-mixin.toml`: fixture para smoke test.

## Formatos de mod

- `.hnmod`: paquete nativo.
- `.hmod`: puede ser solo contenido o contener también código nativo. Se compila únicamente si el archivo incluye `horizon-native.json` y la estructura de mixins que requiere el launcher.
- Fuentes desempaquetadas: `horizon-mixin.toml` o `horizon-native.json` + `mixins/<id>/horizon-mixin.toml`.
- Un `.hmod` sin manifiesto nativo debe rechazarse antes de ejecutar el compilador.

El launcher principal usa `horizon_mods::index::native::Bundle::read` y `native_mods::bundles`; el runner debe preservar el mismo contrato de paquete y no reinterpretar contenido como código nativo.

## Cambios realizados en esta continuación

- Aceptar `.hmod` como entrada en `Upload-And-Build.ps1`, sin asumir que todos son compilables.
- Actualizar `unpack_hnmods.py` para extraer tanto `.hnmod` como `.hmod` y validar que cada paquete tenga manifiesto nativo. Los `.hmod` solo de contenido fallan con un error explícito.
- Rechazar enlaces simbólicos/reparse points en carpetas de mods locales antes de empaquetar.
- Hacer que los scripts locales respeten `HORIZON_LAUNCHER_HOME` y detecten la ubicación configurada en `location.json` / `HORIZON_LAUNCHER_LOCATION_FILE`, con fallback a la carpeta predeterminada.
- Verificar native-data, recursos base y marcador de instalación cuando el importador encuentra una versión que ya existe.
- Aceptar `nightly` como base también en el runner remoto, igual que en el script de subida.
- Medir el espacio libre en el volumen real de `RUNNER_TEMP`, no asumir que siempre es C:.
- Fijar el checkout del launcher en `8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f`, que contiene la descarga pública desde Mojang sin login.
- Limpiar toolchains preinstalados innecesarios en el runner antes de compilar, conservando Visual Studio/MSVC y las herramientas necesarias.
- Aplicar concurrencia solo al job de compilación; las validaciones de scripts y los pushes de documentación ya no cancelan una compilación en cola.

## Flujo y permisos

El Fine-grained PAT que usa el usuario local requiere Contents read/write y Actions read. El workflow build recibe `GITHUB_TOKEN` de solo lectura para descargar el paquete del draft Release. `run_remote_build.ps1` elimina los tokens y variables de autenticación antes de ejecutar `native-build`. El job publish tiene Contents write y solo adjunta el archivo cifrado y limpia la solicitud.

Los mods nativos no están aislados: pueden ejecutar código arbitrario y build scripts, y el runner conserva acceso de red. El usuario debe confiar en las fuentes que sube. No pasar secretos al job build, no usar `pull_request_target` y no publicar el Release draft.

## Runner y límites

El target es Windows x64. El runner estándar es temporal y permite descargar toolchains y compilar sin usar la PC local, pero tiene espacio limitado. El workflow limpia herramientas que no necesita y registra el espacio libre del volumen real. El caché guarda toolchain, dependencias Cargo y el launcher, no el directorio de salida de cada mod.

Si el build falla por espacio, registrar el uso real y decidir si reducir cachés, dividir tareas o usar un runner Windows mayor/self-hosted. No afirmar que el compilador está listo hasta completar el smoke test y una importación real.

## Criterios de aceptación

1. El workflow valida sintaxis de todos los scripts.
2. El smoke test compila el fixture mínimo en Windows x64.
3. La subida local de `.hnmod` completa una solicitud y recibe el resultado cifrado.
4. Un `.hmod` con manifiesto nativo compila; uno solo de contenido se rechaza antes de compilar.
5. El instalador valida SHA-256, no sobrescribe builds diferentes y conserva recursos base locales.
6. El launcher lista la versión importada y el cliente arranca con el mod.
7. La clave privada no aparece en request JSON, logs, artifacts ni Releases.

## Estado

- [x] Flujo remoto cifrado y separación de permisos.
- [x] Importación local del cliente compilado.
- [x] Fuente principal fijada al commit de la descarga Mojang sin login.
- [x] Compatibilidad de .hmod nativo y rechazo de .hmod solo de contenido.
- [x] Validación de native-data al reutilizar una build existente.
- [ ] Smoke test completo en runner Windows x64.
- [ ] Prueba end-to-end de .hnmod.
- [ ] Prueba end-to-end de .hmod nativo.
- [ ] Verificación de arranque local.
