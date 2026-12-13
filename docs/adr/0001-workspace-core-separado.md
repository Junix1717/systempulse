# ADR 0001 — Workspace de Cargo con `systempulse-core` separado

- **Estado:** Aceptada
- **Fecha:** 2026-12-12
- **Decisión de Fase 0:** D1 ([PHASE0.md §13](../PHASE0.md))

## Contexto

El backend de SystemPulse incluye recolectores de métricas, un motor de muestreo, persistencia en SQLite y, más adelante, análisis (alertas, anomalías, diagnósticos). Tauri solo debe actuar como capa de adaptación: ventana, IPC, bandeja y permisos.

Hay que decidir cómo organizar el código Rust para que esa separación se mantenga a lo largo de un proyecto largo, que además sirve para aprender Rust.

## Opciones consideradas

1. **Un solo crate (`src-tauri`) con módulos.** Es lo más simple al empezar, pero la frontera entre la lógica y Tauri depende de la disciplina. Además, cualquier prueba del núcleo compila también Tauri.
2. **Workspace con dos crates:** la librería `crates/systempulse-core` (sin Tauri) y el binario `src-tauri`.
3. **Workspace con muchos crates** (`model`, `collect`, `store`, `analysis`…). La separación es máxima, pero es abstracción prematura y añade fricción con la curva de aprendizaje de Rust (riesgo R10).

## Decisión

Opción 2. El repositorio es un workspace de Cargo (`members = ["crates/*", "src-tauri"]`) con:

- **`systempulse-core`:** modelos, recolectores, motor, almacenamiento, configuración y, en el futuro, análisis. **No depende de `tauri`.**
- **`src-tauri`:** arranque, comandos IPC, puente del bus a `Channel`, estado y capabilities. No contiene lógica de negocio.

## Consecuencias

**Positivas**

- El compilador impone la frontera: el núcleo no puede importar Tauri.
- `cargo test -p systempulse-core` y los benchmarks con `criterion` se ejecutan sin compilar Tauri ni abrir una ventana, así que el desarrollo y el CI son más rápidos.
- El núcleo se puede reutilizar sin refactorizar: un servicio en segundo plano (D11) o una CLI.
- Obliga a diseñar una API pública explícita (`pub` frente a `pub(crate)`).

**Negativas / costes**

- Algo más de configuración inicial: `Cargo.toml` raíz con `[workspace]` y `[workspace.dependencies]`.
- Los errores del núcleo (`thiserror`) hay que traducirlos en `src-tauri` a un tipo serializable para el frontend.
- Un cambio en el núcleo recompila también la app (esto ocurriría igual con un solo crate).

## Revisión

Separar un módulo del núcleo en su propio crate (por ejemplo, `analysis` en la v0.4) solo cuando su tamaño o sus dependencias lo justifiquen, y consultándolo antes.
