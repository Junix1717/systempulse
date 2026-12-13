# ADR 0003 — Alcance del MVP (v0.1)

- **Estado:** Aceptada
- **Fecha:** 2026-12-12
- **Decisión de Fase 0:** D3 ([PHASE0.md §11 y §13](../PHASE0.md))

## Contexto

El brief define 13 requisitos funcionales. Si todos entraran en la primera versión, el cierre se alejaría mucho y la estabilidad y la medición del consumo quedarían en segundo plano. Además, el proyecto sirve para aprender Rust, así que conviene avanzar en tramos cortos y verificables (riesgo R10).

## Opciones consideradas

1. **El MVP tal como lo propone PHASE0:** Fases 1–4, es decir, monitor en tiempo real e historial básico.
2. **El MVP más alertas básicas dentro de la app** (reglas fijas con umbral, duración e histéresis, sin notificaciones nativas ni persistencia), como Fase 4b.
3. **El MVP más alertas y exportación CSV/JSON.**

## Decisión

Opción 1. La v0.1 incluye:

- Overview, CPU, Memoria, Almacenamiento, Red y Procesos con métricas reales.
- Historial persistente en tres niveles (crudo, 1 min y 1 h) con retención automática.
- Settings mínimos: frecuencia, intervalo de almacenamiento, retención, tema y unidades.
- CI en Windows, pruebas del núcleo, logs y la documentación del proyecto.

Las vistas GPU, Diagnostics y Alerts aparecen en la navegación desactivadas, con la etiqueta «Próximamente».

Orden posterior: v0.2, alertas (RF-09) y exportación (RF-12); v0.3, GPU (RF-07) y modo bandeja; v0.4, anomalías (RF-10) y diagnósticos (RF-11); v1.0, optimización (Fase 6) y distribución (Fase 7).

La definición de terminado del MVP es la de PHASE0 §11 (8 h sin fallos, objetivos de consumo, métricas validadas contra el Administrador de tareas y CI en verde).

## Consecuencias

**Positivas**

- Una primera versión cerrable y estable, centrada en la calidad del motor y de las métricas.
- Las alertas se diseñan con historial real disponible, con umbrales calibrados y su historial en SQLite desde el principio.
- No se rehace trabajo: el motor de alertas es un suscriptor más del bus de snapshots y entra en la v0.2 sin tocar recolectores ni el sampler.

**Negativas / costes**

- La v0.1 no tiene alertas, que es la función que más distingue a SystemPulse de un Administrador de tareas. Para el portafolio, el impacto llega con la v0.2.

## Revisión

Cualquier funcionalidad de una versión posterior que se quiera adelantar al MVP se consulta antes y se registra modificando este ADR o con uno nuevo.
