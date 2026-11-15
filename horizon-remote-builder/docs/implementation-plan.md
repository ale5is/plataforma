# Plan técnico y criterios de aceptación

## 1. Fuente reproducible

- Usar el fork de modding \`arismoko/horizon\`, no el upstream antiguo \`horizon-rust/horizon\`.
- Fijar el checkout en \`1151e8d700ed05f5168f9b398406cbd332c62f40\` hasta validar y revisar el siguiente avance.
- Registrar SHA de Horizon, versión/base, SDK build ID, Rust 1.99.1, target triple, sistema operativo, perfil, orden de mods y hashes de entrada.
- No reutilizar una build si cualquiera de esos valores cambia.

## 2. Formatos de entrada

| Entrada | Tratamiento |
|---|---|
| Carpeta con \`horizon-mod.toml\` y \`[native]\`, \`Cargo.toml\`, \`src/\` | Proyecto nativo actual: compilar contra el SDK fijado |
| Archivo \`.hmod\` | Leer el paquete, validar rutas y manifiesto; compilar solo si contiene \`[native]\` |
| \`.hmod\` solo de contenido | No compilar; conservar como paquete de contenido |
| \`.hnmod\` de Starling/legacy | Rechazar en este pipeline y pedir conversión/port compatible |
| Formato desconocido o manifiesto incompleto | Rechazar antes de ejecutar código |

La extracción de paquetes debe rechazar rutas absolutas, \`..\`, enlaces simbólicos, archivos duplicados y tamaños descomprimidos excesivos.

## 3. Pipeline de compilación

1. El runner temporal Windows x64 obtiene el checkout fijado de Horizon y aplica el adaptador.
2. Compila el launcher con Rust 1.99.1.
3. Instala una versión base de Horizon y prepara los recursos de Minecraft desde Mojang. El adaptador usa el descargador oficial con SHA-1 y tamaño; no hace login ni consulta ownership para descargar archivos.
4. Prepara el proyecto nativo y valida su manifiesto, pin de Horizon, dependencias y compatibilidad.
5. Descarga/verifica el SDK firmado de la build exacta. El launcher trae su toolchain Rust 1.99.1 y el linker GNU de Windows x64 con hashes fijados.
6. Compila los mods y componentes nativos necesarios contra el SDK. No recompila el juego completo como fallback.
7. Exporta el target cliente en un directorio externo mediante staging y rename atómico.
8. Escribe metadatos de build, genera SHA-256 por archivo y publica un artefacto.

La compilación inicial puede descargar varios cientos de MB entre SDK, Rust y linker; ejecuciones posteriores en runners efímeros vuelven a descargarlo si no se incorpora una caché segura. No se habilitará una caché Cargo compartida con proyectos no confiables.

## 4. Salida e importación

La salida es un **overlay de versión**. Contiene el ejecutable cliente generado, los metadatos de native mods y los archivos propios de esa build. No contiene los recursos compartidos de la base de Minecraft/Horizon.

El manifiesto debe incluir:
- versión/tag de overlay;
- tag de base requerido;
- build ID y commit Horizon;
- target Windows x64;
- versión Rust y revisión de toolchain;
- IDs y hashes de los mods;
- hashes SHA-256 de los archivos exportados.

El importador local debe comprobar que la base exacta está instalada y preparada, que el target coincide, que los hashes son correctos y que el destino no existe. No debe sobrescribir una build ni cambiar la instancia por defecto sin confirmación.

## 5. Seguridad de Actions

- Runner efímero Windows x64.
- \`permissions: contents: read\`.
- Sin secretos, token de publicación ni credenciales disponibles durante la compilación de código de mods.
- No usar \`pull_request_target\` para ejecutar código externo.
- Checkout de repositorios de mods públicos con \`persist-credentials: false\`.
- No compartir cachés Cargo mutables entre proyectos no confiables.
- Separar compilación y publicación.
- La autorización de código nativo no concede automáticamente permiso a build scripts o proc-macros de dependencias. Si falta el consentimiento requerido, el job debe fallar cerrado.

## 6. Criterios de aceptación

1. El parche se aplica exactamente al commit fijado y falla si cambian los puntos de inserción.
2. \`cargo fmt --check\` y \`cargo check --locked\` pasan en Windows.
3. El launcher modificado puede instalar y preparar la base en el runner sin login Microsoft.
4. Un mod nativo mínimo generado con el template oficial compila con \`--client-output\`.
5. El artefacto contiene \`remote-build.json\`, \`native-mods.json\`, el cliente y hashes SHA-256.
6. Se importa en una instalación local con la misma base, sin sobrescribir otras versiones.
7. El cliente arranca y carga el mod de prueba.
8. Una entrada inválida o un \`.hmod\` de contenido falla antes de ejecutar código.
9. Una compilación repetida registra el mismo input identity y reutiliza el resultado solo si todos los pins coinciden.

## 7. Estado

El primer parche antiguo no aplicaba porque apuntaba a \`horizon-rust/horizon\` y a firmas de funciones anteriores. Se reemplazó por un parcheador determinista para \`arismoko/horizon\`. La primera validación real debe terminar antes de añadir el workflow de producción y el importador local.
