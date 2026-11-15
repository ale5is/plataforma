# Plan técnico y criterios de aceptación

## 1. Fuente y reproducibilidad

- Obtener Horizon desde el repositorio oficial en una revisión explícita (commit SHA), no desde una rama móvil durante una compilación reproducible.
- Registrar SHA de Horizon, versión del juego/base, versión de Rust, target triple, revisión de mixin tooling, perfil y lista ordenada de mods.
- No aceptar un artefacto cacheado si cualquiera de esos valores cambia.

## 2. Resolución de mods

La entrada puede ser una carpeta, un archivo .hmod o un .hnmod, pero la extensión no determina por sí sola el pipeline.

| Entrada | Tratamiento |
|---|---|
| Carpeta con horizon-mod.toml, [native], Cargo.toml y src/ | Proyecto nativo actual; compilar contra el SDK/base exactos |
| .hmod | Inspeccionar manifiesto y contenido; puede incluir contenido, nativo y/o WASM |
| .hnmod | Formato legacy de mixins; aplicar únicamente con el pipeline legacy compatible |
| Formato desconocido/incompleto | Rechazar con diagnóstico, no intentar compilar a ciegas |

El MVP debe definir límites de tamaño, validar rutas de archivos para evitar traversal y rechazar enlaces/rutas que escapen del directorio de entrada.

## 3. Exportación del cliente

La salida no puede ser solamente horizon-client.exe.

Debe contener, según el target real y el instalador del launcher:
- binario cliente compilado;
- archivos base del juego que el runtime necesita;
- bibliotecas y DLL redistribuibles;
- native-mods.json y metadatos equivalentes;
- paquetes de mods requeridos;
- manifiesto de build y checksums SHA-256.

La exportación debe construirse en un directorio temporal externo y publicarse mediante rename atómico. No debe cambiar la instancia seleccionada, la configuración del launcher ni una instalación existente.

## 4. Seguridad de GitHub Actions

Los mods nativos y sus build scripts/proc-macros ejecutan código. Por eso:

- Runner efímero de Windows x64.
- Sin secretos, tokens de publicación ni permisos contents: write en el job que compila mods.
- No usar pull_request_target para ejecutar código aportado por terceros.
- Separar compilación y publicación.
- Fijar las acciones de terceros a SHA completo en el workflow definitivo.
- Limpiar workspace y artefactos temporales.
- No compartir una caché Cargo mutable entre proyectos no confiables.
- Publicar únicamente después de validar la salida y calcular hashes.

## 5. Criterios de aceptación

1. Compilar un mod nativo mínimo contra una versión de Horizon fijada.
2. Generar un paquete cliente completo, no solo el ejecutable.
3. Verificar que cada archivo requerido está presente y que los hashes coinciden.
4. Instalarlo en una instancia de prueba sin modificar otra instancia.
5. Arrancar el cliente y cargar el mod de prueba.
6. Probar que un input inválido falla antes de ejecutar build scripts.
7. Repetir la compilación y comprobar que el manifiesto registra todas las variables relevantes.

## 6. Estado actual y bloqueo

El CLI upstream conocido tiene native-build y modo --server-output. No se ha confirmado una opción equivalente --client-output. El siguiente cambio debe implementarse en el propio pipeline de Horizon: reutilizar la lógica de instalación/copia del target cliente, pero exportar a un staging externo controlado por el usuario. No se debe invocar native-build --client-output hasta que esa opción exista y sus pruebas pasen.
