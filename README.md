# Horizon Remote Builder

Compilador remoto para mods nativos de **Horizon PC**. La rama usa el comando real `horizon-launcher native-build` del proyecto `ale5is/plataforma/main`, ejecutado en un runner Windows x64 de GitHub Actions.

- [Diseño e instrucciones](horizon-remote-builder/README.md)
- [Plan técnico y límites](horizon-remote-builder/docs/implementation-plan.md)
- [Subida, compilación e importación](horizon-remote-builder/scripts/)

La compilación produce el cliente nativo de Horizon con los mods aplicados. El artefacto no incluye assets ni bibliotecas de Minecraft: al importarlo, el instalador local copia la versión base que ya tiene el usuario y coloca encima el ejecutable compilado y sus datos nativos.

**Estado:** infraestructura y scripts añadidos; falta pasar la compilación de prueba Windows x64 y comprobar la importación/arranque real.