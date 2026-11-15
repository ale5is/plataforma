# Horizon Remote Builder

Este repositorio contiene un constructor remoto para mods nativos de Horizon PC.

- [Diseño e instrucciones](horizon-remote-builder/README.md)
- [Plan de implementación](horizon-remote-builder/docs/implementation-plan.md)
- [Parche de exportación de cliente](horizon-remote-builder/patches/0001-client-output.patch)
- [Validación automática](.github/workflows/validate-client-export-patch.yml)

El objetivo es compilar los mods en GitHub Actions y producir una carpeta completa del cliente Horizon, no solamente un ejecutable.

**Estado:** el parche inicial añade `native-build --client-output`. La validación de compilación debe pasar antes de considerar el exportador utilizable. La compilación de mods sigue requiriendo una versión base de Horizon instalada y preparada.
