# Diseño del almacenamiento de SystemPulse

_Última actualización: 2026-12-13 (tarea 1.9, versión inicial)._

> **Estado: diseño provisional, nada implementado todavía.** Este documento recoge el borrador de [PHASE0.md](PHASE0.md) §9. El esquema definitivo, con los tipos exactos, los índices y las migraciones, se escribe en la **tarea 4.1**. Hasta entonces, cualquier cambio de diseño se anota aquí.

> **Plan aprobado el 2026-12-24:** [PHASE4.md](PHASE4.md) §4 y el [ADR 0008](adr/0008-persistencia-fase-4.md) cambian este borrador (sin `process_samples`, `settings` ni `cpu_per_core`; media y máximo en el nivel crudo; migrador propio; sin `mpsc`). Si se contradicen, valen ellos.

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

## Medición previa de memoria (2026-12-18)

Antes de diseñar la Fase 4 se midió cuánta memoria añade SQLite, porque el working set del backend tiene poco margen frente a los 40 MB del ADR 0005. Se hizo con un programa aparte, **fuera del repositorio** (`rusqlite` 0.44 con `bundled` no es todavía dependencia del producto): el esquema de este documento con WAL, `synchronous=NORMAL` y `auto_vacuum=INCREMENTAL`, una conexión que escribe y otra de solo lectura, los datos de **toda la retención** (48 h crudas cada 5 s, 30 días por minuto, 365 días por hora y 7 días de procesos, con 2 volúmenes y 2 interfaces) y después 24 h simuladas: un lote cada 30 s, agregados por minuto y por hora, retención y consultas de historial. Cada caché en un proceso propio. Las cifras que valen para el backend son los **incrementos**, no los totales.

| `cache_size` por conexión | Añadido estable (working set) | Añadido en el pico | Añadido (memoria privada) |
| --- | --- | --- | --- |
| 2 MB (por defecto de SQLite) | +5,3 MB | +7,3 MB | +3,6 MB |
| 1 MB | +3,3 MB | +4,4 MB | +2,2 MB |
| 512 KB | +3,3 MB | +3,7 MB | +2,3 MB |
| 256 KB | +2,9 MB | +2,9 MB | +1,8 MB |

- La memoria no crece en 24 h simuladas con ninguna caché. La base se queda en **27 MB** (estimación anterior: < 50 MB). Un lote de 30 s con sus agregados cuesta ~17 ms.
- **El pico lo da la consulta de 30 días:** ~3 MB de montículo de SQLite con cualquier caché, porque `GROUP BY (ts/cubo)*cubo` ordena en memoria (`temp_store=MEMORY`). Leer las filas en orden de `ts` (la PK) y agrupar en Rust da el mismo resultado con **1,2 MB y 13 ms**, frente a 3,8 MB y 44 ms (caché de 512 KB). Las cuatro consultas (2 h, 7 d, 30 d, 365 d) tardaron ≤ 52 ms, pero con los archivos en la caché de disco de Windows; en frío se mide en la 4.5.
- **Propuesta para la Fase 4:** `cache_size` de 512 KB por conexión y agregación del historial en Rust. Con el backend estable en 35,2 MB (TESTING, «Estabilidad de 3 horas»), quedaría en unos 38–39 MB: dentro de los 40, con poco margen.

## Pendiente (tarea 4.1 y siguientes)

- Tipos SQL exactos e índices.
- PK de `process_samples`. Un PID se reutiliza con el tiempo, así que `(ts, pid)` podría no bastar.
- Cómo se identifica una unidad o una interfaz entre reinicios: letra, GUID del volumen o nombre del adaptador.
- Medición real del tamaño de la base tras 24 h y tras 7 días.
