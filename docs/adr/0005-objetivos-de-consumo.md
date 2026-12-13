# ADR 0005 — Objetivos de consumo de recursos

- **Estado:** Aceptada
- **Fecha:** 2026-12-13
- **Decisión de Fase 0:** D5 ([PHASE0.md §13](../PHASE0.md)); riesgo R1

## Contexto

El brief pide que SystemPulse **no se convierta en una fuente significativa de consumo** mientras monitorea el sistema. Un monitor que usa varios puntos de CPU falsea lo que mide y pierde su razón de ser.

La app tiene dos partes con costes muy distintos:

- El **backend** en Rust (`systempulse.exe`): recolecta, procesa y envía los datos.
- La **ventana** en WebView2 (varios procesos `msedgewebview2.exe`: navegador, GPU, renderizador…): dibuja la interfaz. Es el riesgo R1: probablemente consuma bastante más que el backend.

Sin objetivos numéricos, «bajo consumo» no se puede verificar.

## Decisión

| Qué | Objetivo | Condición |
| --- | --- | --- |
| Backend (proceso Rust) | < 1 % de CPU promedio y < 40 MB de RAM | Muestreando a 1 Hz |
| App completa (backend + WebView2) | < 3 % de CPU promedio | Con la UI visible en Overview, a 1 Hz |
| WebView2 (suma de sus procesos) | < 250 MB de memoria privada | Con la UI completa (fijado tras la 1.10) |

Con dos matices, acordados con el usuario:

1. **La tarea 1.10 solo registra valores; no aprueba ni suspende.** La app vacía todavía no recolecta métricas, así que esa medición es el punto de partida para ver cuánto añade cada fase. Los objetivos se exigen en las tareas **3.5** (Overview con datos reales) y **4.8** (cierre del MVP).
2. **La RAM de WebView2 se fijó con datos reales tras la 1.10**, en lugar de inventar una cifra. **Actualización 2026-12-13:** con la línea base (142,6 MB de memoria privada; 349,7 MB de working set), el usuario aprobó **< 250 MB de memoria privada de WebView2 con la UI completa**, exigido en las tareas 3.5 y 4.8. Se usa la memoria privada porque el working set incluye DLL de Edge compartidas con otros procesos y varía con el resto del sistema.

## Cómo se mide

Para que las mediciones sean comparables entre fases:

- **CPU %:** tiempo de CPU consumido durante la ventana de medición, dividido entre el tiempo transcurrido **y entre el número de procesadores lógicos**. Es la misma normalización que usa el Administrador de tareas (100 % = todos los núcleos ocupados).
- **RAM:** *working set* (lo que Windows llama memoria física en uso del proceso; equivale al RSS) y memoria privada (*private bytes*). El objetivo de 40 MB se refiere al working set.
- **Procesos:** el backend es `systempulse.exe`. La ventana son todos los `msedgewebview2.exe` que descienden de él.
- **Build:** la de **release** con el frontend embebido, que es la que usará el usuario. La de depuración no está optimizada y no es representativa.
- **Condiciones:** portátil **enchufado** y siempre **el mismo plan y modo de energía**. Ambos se anotan con cada resultado en [TESTING.md](../TESTING.md).
- **Procedimiento:** `scripts/measure-consumption.ps1`, que calienta la app, mide durante un tiempo fijo, repite varias veces y da la mediana.

## Consecuencias

**Positivas**

- «Bajo consumo» pasa a ser un criterio verificable, con el mismo método en cada fase.
- Medir backend y WebView2 por separado muestra dónde hay que optimizar.

**Negativas / costes**

- Las mediciones dependen del equipo (CPU híbrida i7-1255U) y del estado del sistema; solo son comparables entre sí en el mismo equipo y con las mismas condiciones.
- Si WebView2 supera por sí solo el 3 % de CPU, habrá que aplicar las mitigaciones de R1: pausar la UI cuando la ventana está oculta, agrupar los mensajes IPC y desactivar las animaciones de los gráficos.
