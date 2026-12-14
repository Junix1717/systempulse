# Diseño del almacenamiento de SystemPulse

_Última actualización: 2026-12-13 (tarea 1.9, versión inicial)._

> **Estado: diseño provisional, nada implementado todavía.** Este documento recoge el borrador de [PHASE0.md](PHASE0.md) §9. El esquema definitivo, con los tipos exactos, los índices y las migraciones, se escribe en la **tarea 4.1**. Hasta entonces, cualquier cambio de diseño se anota aquí.

## Principios

- **Local:** un único archivo SQLite en `%LOCALAPPDATA%\SystemPulse\systempulse.db` (ruta: `systempulse_core::paths::data_dir()`). Nada sale del equipo.
- **Sin pérdidas silenciosas:** si no se puede escribir, se registra en el log y se avisa; nunca se descartan datos sin dejar rastro.
- **Bajo coste:** escritura por lotes, pocas filas por muestra y retención por niveles, para limitar la CPU, el tamaño del archivo y el desgaste del SSD (riesgo R8).
- **Objetivo de tamaño:** que la base se estabilice por debajo de unos 50 MB con los valores por defecto. Es una estimación que se validará en la Fase 4.

## Niveles de resolución

| Nivel | Resolución | Retención por defecto | Contenido | Filas/día aprox. |
| --- | --- | --- | --- | --- |
| Crudo | Intervalo de almacenamiento (por defecto 5 s; de 1 a 60 s) | 48 h | Media de los snapshots de la ventana | 17.280 por tabla |
| Minuto | 1 min | 30 días | avg / min / max por métrica | 1.440 |
| Hora | 1 h | 365 días | avg / min / max / p95 | 24 |

Los valores por defecto (intervalo y retenciones) los fija la decisión **D6** ([ADR 0006](adr/0006-frecuencias-y-retencion.md), aprobada el 2026-12-13). El nivel crudo guarda la **media** de los snapshots de cada ventana de almacenamiento, no un valor instantáneo, para no perder los picos cortos.

## Esquema (borrador)

| Tabla | Columnas | Clave primaria | Notas |
| --- | --- | --- | --- |
| `system_samples` | `ts`, `cpu_total`, `cpu_freq_mhz`, `cpu_per_core`, `mem_used`, `mem_total`, `commit_used`, `commit_limit`, `swap_used` | `ts` | `cpu_per_core` es un BLOB con un array de `f32`: evita una fila por núcleo y por muestra |
| `disk_samples` | `ts`, `disk_id`, `read_bps`, `write_bps`, `used_bytes`, `total_bytes` | `(disk_id, ts)` | |
| `net_samples` | `ts`, `iface_id`, `rx_bps`, `tx_bps`, `rx_total`, `tx_total` | `(iface_id, ts)` | |
| `process_samples` | `ts`, `pid`, `name_id`, `cpu_pct`, `mem_bytes` | por definir | Solo el top 10 por CPU y el top 10 por RAM cada 60 s, retenidos 7 días. Guardar todos los procesos en cada muestra multiplicaría el volumen por unas 300 |
| `disks`, `interfaces`, `process_names` | id + texto | id | Tablas de dimensión: normalizan los textos repetidos |
| `*_1m`, `*_1h` | Las mismas métricas con `avg`, `min`, `max` (y `p95` en `_1h`) | Igual que su tabla cruda | Agregados del downsampling |
| `settings` | `key TEXT`, `value TEXT` | `key` | Configuración de la app |
| `alerts`, `alert_rules`, `anomalies` | — | — | v0.2 y posteriores |

**Timestamps:** `INTEGER` en ms Unix UTC. La zona horaria se aplica solo en la UI.

## Configuración de SQLite

| Ajuste | Valor | Motivo |
| --- | --- | --- |
| `journal_mode` | `WAL` | Los lectores del historial no bloquean al escritor |
| `synchronous` | `NORMAL` | Suficientemente seguro con WAL y mucho más barato que `FULL` |
| `temp_store` | `MEMORY` | Las tablas temporales de las consultas no tocan el disco |
| `foreign_keys` | `ON` | Integridad con las tablas de dimensión |
| Tablas con PK compuesta | `WITHOUT ROWID` | Los datos se guardan ordenados por la PK: menos espacio y rangos de `ts` más rápidos |

Crate: `rusqlite` con la feature `bundled` (incluye SQLite, sin depender de una DLL del sistema). Migraciones con `rusqlite_migration`, versionadas en `user_version` y aplicadas al arrancar.

## Escritura

- Un **hilo escritor dedicado** recibe las muestras por un canal `mpsc` acotado.
- Inserta **por lotes cada 15–30 s** dentro de una transacción: menos `fsync`, menos CPU y menos desgaste del SSD.
- En el mismo hilo se ejecutan el downsampling (cada minuto agrega el minuto anterior y cada hora la hora anterior), la retención (borrado por rangos de `ts`) y un `VACUUM` incremental semanal.
- Al cerrar la app, el escritor vacía el último lote (apagado ordenado con `CancellationToken`).

## Lectura

- `get_history(range, resolution, metrics)` se ejecuta en `spawn_blocking` con una **conexión propia de solo lectura**.
- Elige el nivel según el rango: hasta 2 h, crudo; hasta 7 días, minuto; más, hora.
- Limita la respuesta a unos **2.000 puntos por serie**, que es lo útil para un gráfico.
- Objetivo: una consulta de 30 días en < 200 ms (tarea 4.5).

## Pendiente (tarea 4.1 y siguientes)

- Tipos SQL exactos e índices.
- PK de `process_samples`. Un PID se reutiliza con el tiempo, así que `(ts, pid)` podría no bastar.
- Cómo se identifica una unidad o una interfaz entre reinicios: letra, GUID del volumen o nombre del adaptador.
- Medición real del tamaño de la base tras 24 h y tras 7 días.
