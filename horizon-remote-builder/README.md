# Horizon Remote Native Mod Builder

Compilador remoto experimental para mods nativos de la rama de modding de Horizon. La PC local prepara/sube el proyecto y recibe el overlay compilado; el trabajo pesado se ejecuta en un runner temporal Windows x64 de GitHub Actions.

## Fuente técnica fijada

- Repositorio de modding: https://github.com/arismoko/horizon
- Revisión probada por este proyecto: \`1151e8d700ed05f5168f9b398406cbd332c62f40\`
- Documentación nativa: https://github.com/arismoko/horizon/blob/main/docs/modding/src/how-to/native-mods.md
- Documentación del SDK: https://github.com/arismoko/horizon/tree/main/docs/modding/src/reference/sdk

Esta es una bifurcación de modding, no el repositorio oficial upstream. Se fija un commit para que un cambio futuro de la rama main no rompa una compilación en curso.

## Qué se compila

En esta rama actual, un mod nativo es un proyecto Rust con:

- \`horizon-mod.toml\` y una sección \`[native]\`;
- \`Cargo.toml\`;
- \`src/\`.

El archivo empaquetado \`.hmod\` puede ser de contenido o nativo: se inspecciona el manifiesto, no se decide solo por la extensión. Un \`.hmod\` de contenido no se compila. El \`.hnmod\` de Starling/formatos anteriores no es intercambiable con el formato actual y no entra en este pipeline sin conversión.

\`cargo horizon-mod build\` empaqueta el proyecto en \`.hmod\`; no es la compilación nativa final. La compilación nativa la realiza \`horizon-launcher native-build\` contra el SDK firmado de la versión exacta de Horizon. El juego no se recompila completo: se compilan los mods y los componentes nativos que el SDK requiere.

## Qué agrega el adaptador

El script \`scripts/apply_remote_patches.py\` adapta el checkout fijado para agregar:

- \`native-build FOLDER --client-output DIR\`: compila para el cliente y exporta el overlay sin seleccionar ni modificar una instancia.
- Descarga pública de los archivos de Minecraft desde Mojang para preparar la base del runner, sin exigir login Microsoft. Se mantienen las comprobaciones de tamaño y SHA-1.

El export es un **overlay de versión**, no una copia autónoma de Minecraft. Incluye el cliente compilado y los metadatos de la build, pero reutiliza los recursos preparados de su versión base. La instalación local debe tener instalada y preparada exactamente esa base.

## Estado

- [x] Identificar el pipeline actual: SDK firmado, toolchain Rust fijado por Horizon y target Windows GNU x64.
- [x] Corregir el destino del adaptador: \`arismoko/horizon\`, no el upstream antiguo.
- [x] Crear un parcheador determinista que falla si cambian los puntos de inserción.
- [x] Preparar un workflow Windows que aplica el adaptador y ejecuta \`cargo check\`.
- [ ] Confirmar que el parcheador aplica sobre el commit fijado.
- [ ] Completar la compilación del launcher modificado.
- [ ] Compilar un mod nativo mínimo de prueba.
- [ ] Publicar el overlay con manifiesto y hashes SHA-256.
- [ ] Probar la importación en una instalación local con la misma base.
- [ ] Probar que el cliente arranca y carga el mod.

La ejecución de validación está en Actions: \`.github/workflows/validate-client-export-patch.yml\`. Hasta que termine en verde, no se considera compilado.

## Seguridad

Los mods nativos y algunas dependencias pueden ejecutar código con los permisos del proceso de compilación. Los jobs deben ser manuales, efímeros, sin secretos ni permisos de escritura y sin cachés mutables compartidas entre proyectos no confiables. La autorización para compilar un mod no equivale a confiar automáticamente en sus build scripts o proc-macros; si el launcher solicita consentimiento para dependencias, el job debe detenerse de forma segura.

## Próximas fases

1. Validar el parche y compilar el launcher.
2. Ejecutar una compilación real de un mod nativo mínimo en Windows x64.
3. Añadir entrada por repositorio público o paquete \`.hmod\`, verificación del manifiesto, hashes y artefacto descargable.
4. Añadir el importador local que instala el overlay solo cuando coincide la versión base.
