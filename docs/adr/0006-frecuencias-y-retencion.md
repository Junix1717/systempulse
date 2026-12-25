# ADR 0006 — Frecuencias de muestreo y retención por defecto

- **Estado:** Aceptada; modificada en parte por el [ADR 0008](0008-persistencia-fase-4.md) (2026-12-24): sin historial de procesos en el MVP, y el nivel crudo guarda media **y máximo**
- **Fecha:** 2026-12-13
- **Decisión de Fase 0:** D6 ([PHASE0.md §13](../PHASE0.md)); riesgos R7 y R8

## Contexto

El sampler (tarea 2.8) necesita un intervalo por defecto y un tamaño de *ring buffer*; el almacenamiento (Fase 4), un intervalo de escritura y una retención por nivel. PHASE0 proponía UI a 1 s, almacenamiento a 5 s y retención 48 h / 30 d / 365 d, con valores **instantáneos** en el nivel crudo.

Antes de decidir se midió un ciclo real con los cinco recolectores de la Fase 2 (30 ciclos a 1 Hz, build de release, i7-1255U con Windows 11 Home 26300):

| Recolector | Mediana | Máximo |
| --- | --- | --- |
| CPU (PDH) | 0,28 ms | 1,1 ms |
| Memoria | 0,20 ms | 0,7 ms |
| Discos | 0,53 ms | 3,7 ms |
| Red | 1,69 ms | 5,3 ms |
| Procesos | 4,97 ms | 6,8 ms |

Un ciclo completo cuesta ~8 ms (con procesos) y el proceso consumió ~0,07 % de la CPU del equipo, muy por debajo del objetivo de < 1 % ([ADR 0005](0005-objetivos-de-consumo.md)). Un `Snapshot` sin procesos ocupa ~870 bytes en JSON; la lista de ~300 procesos, ~21 KB.

## Decisión

| Parámetro | Por defecto | Rango configurable | Motivo |
| --- | --- | --- | --- |
| Muestreo y actualización de la UI | **1 s** | 0,5–5 s | Como el Administrador de tareas en «Normal». El ciclo cuesta ~8 ms: hay margen. 500 ms es el mínimo de RNF-10 |
| Procesos | **1 s**, solo con alguna vista suscrita (tarea 2.9) | El mismo intervalo | 5 ms y 21 KB por segundo son asumibles; sin la vista abierta no se recolectan |
| *Ring buffer* del sampler | **300 snapshots** (5 min a 1 s), sin la lista de procesos | Fijo | Las vistas arrancan con 5 minutos de datos en vez de vacías; < 1 MB |
| Almacenamiento crudo | **Cada 5 s, la media** de los snapshots de esa ventana | 1–60 s | Ver «Cambio respecto a PHASE0» |
| Retención crudo / 1 min / 1 h | **48 h / 30 días / 365 días** | Configurable en Settings (tarea 4.7) | Base estimada < 50 MB; se mide en la Fase 4 |
| Historial de procesos | Top 10 por CPU + top 10 por RAM cada 60 s, **7 días** | Fijo en el MVP | Ya acordado en PHASE0 §9 |

### Cambio respecto a PHASE0

El nivel crudo guarda la **media de la ventana** de almacenamiento, no un valor instantáneo. Guardar uno de cada cinco snapshots perdería los picos cortos (un pico de CPU de 2 s desaparecería del historial). El coste es despreciable: los snapshots de la ventana ya están en el *ring buffer*. Si hiciera falta también el máximo de la ventana, se añade en la Fase 4.

## Consecuencias

**Positivas**

- La 2.8 tiene valores concretos: intervalo de 1 s y *ring buffer* de 300 snapshots.
- El historial crudo refleja la carga media real de cada ventana, sin perder ráfagas.
- Los valores se apoyan en una medición real del coste del ciclo, no en estimaciones.

**Negativas / costes**

- La media suaviza: un pico de 1 s al 100 % aparece como 20 % en una ventana de 5 s. Para picos exactos están el *ring buffer* (5 min) y, si hace falta, el máximo por ventana en la Fase 4.
- Las cifras de coste son de este equipo; en otro pueden variar (sobre todo procesos, que crece con el número de procesos e hilos).
- El tamaño de la base (< 50 MB) sigue siendo una estimación hasta la Fase 4.
