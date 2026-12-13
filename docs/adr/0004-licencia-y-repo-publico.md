# ADR 0004 — Licencia dual MIT OR Apache-2.0 y repositorio público

- **Estado:** Aceptada
- **Fecha:** 2026-12-12
- **Decisión de Fase 0:** D10 ([PHASE0.md §13](../PHASE0.md))

## Contexto

SystemPulse es un proyecto personal pensado para el portafolio. La tarea 1.2 crea el repositorio y el archivo de licencia, así que hay que decidir antes la licencia y la visibilidad.

Todas las dependencias previstas tienen licencias permisivas: Tauri y `windows` (MIT/Apache-2.0), sysinfo y rusqlite (MIT), SQLite (dominio público), ECharts (Apache-2.0) y Angular (MIT). Cualquier licencia para el proyecto es compatible con ellas.

## Opciones consideradas

**Licencia:** dual MIT OR Apache-2.0, solo MIT, solo Apache-2.0, GPL-3.0, o ninguna (todos los derechos reservados).

**Visibilidad:** público desde el primer commit, o privado y abrirlo más adelante.

## Decisión

- Licencia **dual MIT OR Apache-2.0**, la convención del ecosistema Rust. Apache-2.0 aporta la cesión explícita de patentes y MIT la máxima simplicidad. Deja `systempulse-core` reutilizable sin fricción (ADR 0001).
- Repositorio **público desde el primer commit**.

## Consecuencias

**Positivas**

- La historia de commits y los ADR muestran el proceso de desarrollo, que aporta valor al portafolio.
- GitHub Actions no tiene coste en repos públicos, algo relevante porque las compilaciones de Tauri en runners de Windows son largas.
- Licencia reconocible para la comunidad Rust.

**Negativas / costes y mitigaciones**

- El código de las primeras etapas queda visible. Se acepta como parte del proceso.
- El email del autor queda en cada commit. **Mitigación:** antes del primer commit se configura en el repo la dirección noreply de GitHub.
- Riesgo de publicar por error datos locales. **Mitigación:** la base de datos y los logs viven en `%LOCALAPPDATA%`, fuera del repo, y además el `.gitignore` excluye `*.db*`, `*.log`, `target/` y `node_modules/`.
- Hay que mantener dos archivos de licencia (`LICENSE-MIT` y `LICENSE-APACHE`).

## Pendiente

El nombre del titular del copyright se pide al usuario en la tarea 1.2.
