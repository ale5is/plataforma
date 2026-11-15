# Horizon Remote Native Mod Builder

Proyecto independiente para trasladar la compilación de mods nativos de Horizon a GitHub Actions. El equipo local solo prepara/selecciona los mods y descarga el resultado; la compilación pesada se ejecuta en un runner de Windows.

## Estado

**Fase 0 — estructura y verificación del upstream.** Este repositorio todavía no genera un cliente instalable. No se debe presentar un ZIP como compilación hasta implementar y probar la exportación completa del cliente.

## Repositorio de referencia

- Upstream: https://github.com/horizon-rust/horizon
- Fork de referencia: https://github.com/arismoko/horizon
- Documentación de mods nativos: https://arismoko.github.io/horizon/how-to/native-mods.html
- Issue de herramienta de build independiente: https://github.com/horizon-rust/horizon/issues/11671
- Issue de builds precompiladas: https://github.com/horizon-rust/horizon/issues/11859

El código fuente del launcher no se copia a mano en esta carpeta: el workflow obtiene una revisión concreta del repositorio upstream. Así evitamos mantener una copia divergente y podemos fijar exactamente la versión compilada.

## Objetivo de uso

1. Seleccionar una revisión de Horizon y una carpeta/paquete de mods.
2. Detectar el formato por su manifiesto y estructura, no solamente por la extensión.
3. Validar compatibilidad y dependencias antes de ejecutar código de terceros.
4. Compilar en un runner Windows x64 temporal, sin secretos ni permisos de escritura durante la fase de compilación.
5. Exportar el cliente completo: ejecutable, archivos base requeridos, DLL/runtime, bibliotecas, metadatos y paquetes de mods.
6. Generar hashes SHA-256 y un manifiesto de procedencia.
7. Descargar el artefacto e instalarlo en Horizon sin sobrescribir la instancia existente.

## Formatos

No se debe asumir que .hmod y .hnmod son intercambiables:

- Los proyectos nativos actuales pueden ser carpetas con horizon-mod.toml (sección [native]), Cargo.toml y src/.
- .hmod puede empaquetar contenido y/o componentes nativos o WASM; debe inspeccionarse su manifiesto.
- .hnmod corresponde al formato legacy de mixins nativos y requiere su pipeline específico.
- cargo horizon-mod build empaqueta contenido; no sustituye la compilación del motor/cliente nativo.

El MVP debe rechazar explícitamente formatos o pasos post-build que todavía no soporte. Nunca debe ignorarlos silenciosamente.

## Próximo hito técnico

Implementar en el código de Horizon una exportación cliente equivalente al modo autónomo de servidor, pero con staging externo y sin modificar la instancia ni la configuración del launcher. El CLI actual documentado ofrece --server-output; no se debe asumir que --client-output ya existe.

Después se conectará este proyecto con GitHub Actions para compilar y publicar el artefacto cliente completo.
