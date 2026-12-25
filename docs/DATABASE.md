# Almacenamiento de SystemPulse

_Última actualización: 2026-12-25 (tarea 4.7)._

> **Estado:** la app guarda los tres niveles y borra lo que supera su plazo (tareas 4.1 a 4.4, `systempulse_core::store`), y la vista Historial los muestra con `get_history` (4.5 y 4.6). El intervalo y la retención se eligen en Configuración (4.7). Plan completo en [PHASE4.md](PHASE4.md); decisiones en el [ADR 0008](adr/0008-persistencia-fase-4.md).

## Principios

- **Local:** un único archivo SQLite en `%LOCALAPPDATA%\SystemPulse\systempulse.db` (`systempulse_core::paths::database_file()`). Nada sale del equipo.
- **Sin pérdidas silenciosas:** lo que no se pueda guardar se cuenta, se registra y se avisa.
- **Bajo coste:** escritura por lotes, pocas filas por muestra y retención por niveles, para limitar la CPU, el tamaño del archivo y el desgaste del SSD (riesgo R8).
- **Objetivo de tamaño:** < 50 MB con los valores por defecto. La medición previa dio 27 MB con un borrador que guardaba más datos.

## Niveles de resolución

| Nivel | Resolución | Retención por defecto | Contenido | Filas/día |
| --- | --- | --- | --- | --- |
| Crudo | 5 s (de 1 a 60 s) | 48 h | Media y máximo de la ventana | 17.280 |
| Minuto | 1 min | 30 días | Media y máximo; mínimo de CPU y memoria | 1.440 |
| Hora | 1 h | 365 días | Como el minuto, más el percentil 95 | 24 |

Las filas son por tabla y, en disco y red, por dispositivo. Frecuencias y retención: [ADR 0006](adr/0006-frecuencias-y-retencion.md) (D6); el máximo en el nivel crudo, D16.

## Esquema (versión 1)

SQL completo, con comentarios: [`0001_initial.sql`](../crates/systempulse-core/src/store/migrations/0001_initial.sql).

| Tabla | Clave primaria | Contenido |
| --- | --- | --- |
| `disks` | `id`; único `(mount_point, label)` | Unidades vistas alguna vez |
| `interfaces` | `id`; único `guid` | Interfaces de red y su nombre |
| `system_raw`, `system_1m`, `system_1h` | `ts` | CPU, frecuencia efectiva, memoria, memoria comprometida y **totales** de disco y red |
| `disk_raw`, `disk_1m`, `disk_1h` | `(disk_id, ts)` | Lectura y escritura por unidad, bytes usados y totales |
| `net_raw`, `net_1m`, `net_1h` | `(iface_id, ts)` | Recepción y envío por interfaz |
| `rollup_state` | `level` | `until_ts`: hasta dónde (exclusivo) se agregaron los niveles `1m` y `1h` |

**Convenciones:**

- `ts` es el inicio de la ventana en ms Unix UTC, múltiplo de su duración. La zona horaria se aplica solo en la UI.
- `n` cuenta las muestras de la ventana (siempre > 0). Las medias de los agregados se ponderan con ella.
- `NULL` significa «sin dato», nunca 0.
- Sufijos `_avg`, `_min`, `_max` y `_p95`. Unidades base: bytes, bytes/s, MHz y % de 0 a 100.
- **Tablas `STRICT`:** SQLite convierte tipos en silencio por defecto; así rechaza, por ejemplo, un texto en una columna numérica.
- **`WITHOUT ROWID`** en las de clave compuesta: los datos quedan ordenados por dispositivo y tiempo, así que no hace falta ningún índice más.

**Por qué los totales están en `system_*`:** el máximo de una suma no se puede calcular con los máximos de cada dispositivo, porque no ocurren a la vez.

**Identidad:** una unidad es su letra y su etiqueta, para no mezclar dos pendrives que usen `E:`. Limitación: renombrarla inicia otra serie, y dos unidades con la misma letra y etiqueta se confunden. Una interfaz es su GUID.

## Migraciones

- Migrador propio (`store::schema`, D15). La versión se guarda en `user_version`, dentro del archivo.
- **Una transacción por versión**, que incluye el cambio de número: si algo falla, el esquema y la versión se quedan como estaban.
- Si dos instancias abren a la vez una base nueva, una migra y la otra espera (`BEGIN IMMEDIATE` y `busy_timeout` de 5 s).
- Una base de una versión **más nueva** se rechaza antes de escribir nada en ella.
- **Una migración publicada no se edita nunca.** Para cambiar el esquema se añade `000N_….sql` y su línea en `MIGRATIONS`.

## Configuración de SQLite

`store::open` la aplica en cada conexión de escritura.

| Ajuste | Valor | Motivo |
| --- | --- | --- |
| `auto_vacuum` | `INCREMENTAL` | Devuelve espacio por partes. Va **primero**: solo tiene efecto en una base sin nada escrito, y activar WAL ya escribe |
| `journal_mode` | `WAL` | Los lectores del historial no bloquean al escritor |
| `synchronous` | `NORMAL` | No corrompe la base ante un corte de luz, aunque puede perder las últimas transacciones. Mucho más barato que `FULL` |
| `foreign_keys` | `ON` | Integridad con `disks` e `interfaces`. SQLite la trae desactivada |
| `temp_store` | `MEMORY` | Las tablas temporales no tocan el disco |
| `cache_size` | 512 KB | Ver la medición de memoria |

`rusqlite` 0.44 con `bundled` (SQLite dentro del ejecutable) y `cache` (sentencias preparadas reutilizables).

## Escritura (tarea 4.2)

- El hilo `systempulse-store` lee el `broadcast` del sampler, agrupa en ventanas (`store/window.rs`) y escribe un lote cada 30 s en una transacción (D17, `store/writer.rs`).
- **Al cerrar:** el sampler se detiene, el canal se cierra y el hilo guarda la ventana abierta y el último lote. SQLite vuelca entonces el WAL en la base.
- **Si no se puede escribir** (disco lleno, base bloqueada), el lote se deshace entero y sus ventanas esperan en memoria hasta el siguiente intento, con un máximo de 1 h. Después se descartan las más antiguas y se cuentan.
- **Si el hilo se retrasa** más de lo que cabe en el canal (16 snapshots), recupera del *ring buffer* sin duplicar.
- **Una sola instancia escribe:** toma el bloqueo de Windows sobre `systempulse.lock`, un archivo vacío que se queda en la carpeta. La otra reintenta en cada lote y toma el relevo si la primera se cierra.
- **Base dañada:** se renombra a `systempulse.db.corrupt-<fecha UTC>` (con su `-wal` y `-shm`) y se crea otra. Una vez por sesión como máximo. Nunca se borra.
- **Hora repetida:** si ya hay una fila para esa ventana (el reloj retrocedió, o la app se reabrió dentro de la misma ventana; con ventanas de 60 s, reabrirla puede costar hasta un minuto), se conserva la anterior y se cuenta el conflicto. Los ajustes del reloj de menos de una ventana no la parten.
- `Store::status()` da el estado (`StoreState`) y los contadores. `get_history_status` los envía a la vista Historial, que avisa si no se está guardando, si se perdió algo o si la base se sustituyó.

**Limitación con muestreo de 5 s:** cada ventana recibe una sola muestra. Si cae justo en el límite entre dos, unos milisegundos de variación pueden dejar una ventana con dos muestras y la siguiente vacía. La consulta lo tiene en cuenta (ver «Lectura»).

**Para pruebas con la app real:** la variable `SYSTEMPULSE_DATA_DIR` sustituye la carpeta de datos completa (base, ajustes y logs).

## Agregados (tarea 4.3)

`store/rollup.rs`, en el mismo hilo, después de cada lote y en transacciones aparte: si un agregado falla, las ventanas ya están guardadas y se reintenta en el siguiente lote.

- **El minuto sale del nivel crudo y la hora, del minuto.** Las filas se leen por orden de clave y se agrupan en Rust.
- **Cuándo se cierra un minuto:** cuando ya hay una ventana posterior, no cuando lo dice el reloj. Los minutos sin ventanas no se crean: son huecos.
- **`rollup_state` avanza en la misma transacción** que las filas. Si la app muere a mitad, al volver sigue donde estaba, y repetir un tramo da el mismo resultado.
- **Trabajo atrasado:** se agrega por tramos (6 h de ventanas o 72 h de minutos por transacción), con un límite de 200 ms por lote para no retrasar el cierre.

| Columna | Cálculo |
| --- | --- |
| `n` | Suma |
| `_avg` | Media ponderada por `n`, sin las filas a `NULL` |
| `_max` | El mayor de los máximos: el pico real de 1 s |
| `_min` | La menor de las **medias** de ventana (5 s): el nivel crudo no guarda mínimos |
| `_p95` (solo hora) | Percentil 95 de las **medias por minuto**, por rango más cercano y sin ponderar |
| `mem_total`, `commit_limit`, `used_bytes`, `total_bytes` | Último valor conocido |

- **Si el reloj retrocede** y llegan ventanas nuevas a un minuto u hora ya agregados, se rehacen en la misma transacción que las guarda.
- **Un agregado nunca se sustituye por otro con menos muestras.** Así, rehacer un minuto cuyo origen ya haya borrado la retención no lo empeora.

## Retención (tarea 4.4)

`store/retention.rs`, en el mismo hilo: al arrancar y cada hora, cuando los agregados están al día.

- **Nunca borra algo sin agregar:** el corte de cada nivel no pasa del `until_ts` del siguiente, y baja al minuto o a la hora completa para no dejar intervalos a medias.
- **Por tramos:** 6 h de ventanas, 3 días de minutos o 90 días de horas por transacción, con un límite de 200 ms por lote. Si no termina, sigue en el lote siguiente.
- **Plazos:** `StoreOptions::retention` (`Retention`), configurables (ver «Ajustes»).
- **Vacuum incremental:** después de borrar, solo si sobra más de 1 MB libre en el archivo. Por debajo de eso, las escrituras siguientes reutilizan el espacio, y devolverlo solo gastaría disco. El archivo encoge cuando SQLite vuelca el WAL.
- `disks` e `interfaces` no se limpian: son pocas filas y muy pequeñas.

**Si el reloj se adelanta por error** (riesgo F4-3), todo parecería caducado. Mientras el último hueco de más de un día tenga menos de un día de datos detrás, la retención usa la hora **anterior al hueco**. No necesita guardar nada, y cumple también con quien usa la app un rato por semana: esperar 24 h seguidas de datos habría dejado crecer la base sin límite. Además, nunca se adelanta al reloj de Windows, por si quedaron filas fechadas en el futuro.

**Limitaciones:** si el reloj sigue mal más de un día con la app en marcha, se borra lo que esa hora diga. Las filas fechadas en el futuro se quedan hasta que les llegue su plazo.

## Ajustes (tarea 4.7)

`Store::configure(StoreOptions)` cambia la ventana y la retención sin reiniciar el hilo: viajan por un `watch` y se miran con cada muestra.

| Ajuste (`settings.json`) | Opciones (por defecto, en negrita) |
| --- | --- |
| `storeIntervalMs` | 1, **5**, 15, 30 o 60 s |
| `rawRetentionHours` | 24, **48** o 168 h |
| `minuteRetentionDays` | 7, **30** o 90 días |
| `hourRetentionDays` | 90 o **365** días |

- **Reducir la retención borra al momento**, no en la limpieza de la hora siguiente. La confirmación la pide la vista; el comando `update_settings` aplica lo que recibe.
- **Alargar la ventana espera al próximo límite de la nueva.** Al pasar de 5 a 60 s a mitad de un minuto, la ventana de 60 s empezaría a la misma hora que una de 5 s ya guardada, y se descartaría por repetida.
- **Valores fuera de la lista** en el archivo: se usa la opción siguiente hacia arriba, para no conservar menos de lo pedido (salvo que se pida más que el máximo).
- **`settings.json` dañado:** retención máxima, no la de por defecto. No se sabe qué había elegido el usuario, y conservar de más tiene arreglo.
- **Tamaño:** `store::disk_usage` suma la base y su WAL. Con la app abierta incluye el WAL, que no encoge hasta cerrarla: en la prueba, 18,0 MB antes de reducir la retención, 13,5 después y 7,2 al cerrar.

## Lectura (tarea 4.5)

**Ventanas de distinta duración** (4.7): si se cambió el intervalo en la última hora, el gráfico de 1 h usa el paso más largo de los guardados. Con el corto, cada fila de 60 s dejaría 11 huecos falsos. La duración no se guarda; se deduce de tres filas seguidas con la misma separación, así que con solo una o dos ventanas largas aún se vería un hueco falso.

`store/query.rs`. El comando `get_history(range, disk, network)` la llama dentro de `spawn_blocking`. `disk` y `network` son el `id` de una unidad o una interfaz (cada respuesta trae la lista de las que tienen datos) o `null` para el total.

| Rango | Nivel | Paso | Puntos por serie | Estadísticas |
| --- | --- | --- | --- | --- |
| 1 h | crudo | 5 s (o la ventana, si es mayor) | 720 | crudo |
| 24 h | minuto | 1 min | 1.440 | minuto |
| 7 días | minuto | 10 min | 1.008 | minuto |
| 30 días | hora | 1 h | 720 | minuto |

- **Rejilla uniforme:** `startMs`, `stepMs` y un array por serie, con `null` en los huecos. Solo entran intervalos terminados: en 30 días, la hora en curso aparece al completarse. Las filas fechadas en el futuro quedan fuera.
- **Conexión de solo lectura por consulta**, con caché de 512 KB, que se cierra al terminar. No bloquea al escritor ni espera por él. Una sola transacción: todas las series ven la base en el mismo instante. Leer nunca crea ni migra la base; si falta, todo son huecos.
- **Estadísticas:** media ponderada, máximo real y p95 (rango más cercano) de las medias del nivel. Si la retención de minutos no cubre las mismas horas, las de 30 días usan las horas; `statsLevel` dice cuál.
- **Huecos falsos:** con muestreo de 5 s, una ventana vacía junto a otra con dos muestras no es un hueco, sino una muestra que cruzó el límite: toma el valor de esa vecina. Solo se aplica si las vecinas tienen una o dos muestras.
- **Lectura anticipada:** antes de los rangos de 7 y 30 días se lee el archivo de corrido (máximo 128 MB) para que Windows lo deje en su caché. Las tablas crecen a la vez, así que sus páginas están repartidas, y pedir miles de 4 KB al disco es lento.

**Tiempos** con toda la retención llena (33,6 MB, 2 unidades y 2 interfaces) y una unidad y una interfaz elegidas; mediana y peor caso de 10 (`history_probe`, 2026-12-25, enchufado). «En frío» = archivo fuera de la caché de Windows, sin reiniciar:

| Rango | En frío | En caliente | JSON |
| --- | --- | --- | --- |
| 1 h | 9 ms (10) | 4 ms (5) | 89 KB |
| 24 h | 17 ms (24) | 4 ms (7) | 178 KB |
| 7 días | 45 ms (61) | 16 ms (19) | 127 KB |
| 30 días | 65 ms (89) | 36 ms (43) | 89 KB |

**Tras reiniciar el equipo** (2026-12-25, primera lectura del archivo desde el arranque, una sola medición), 30 días tardó **102 ms**.

Sin la lectura anticipada, 30 días en frío tardaba 188 ms, con un peor caso de 358 (base de 29,6 MB, con menos columnas).

## Medición previa de memoria (2026-12-18)

Antes de diseñar la Fase 4 se midió cuánta memoria añade SQLite, porque el working set del backend tiene poco margen frente a los 40 MB del ADR 0005. Se hizo con un programa aparte, **fuera del repositorio** (`rusqlite` 0.44 con `bundled` no es todavía dependencia del producto): el borrador de esquema de entonces (con procesos y uso por núcleo) con WAL, `synchronous=NORMAL` y `auto_vacuum=INCREMENTAL`, una conexión que escribe y otra de solo lectura, los datos de **toda la retención** (48 h crudas cada 5 s, 30 días por minuto, 365 días por hora y 7 días de procesos, con 2 volúmenes y 2 interfaces) y después 24 h simuladas: un lote cada 30 s, agregados por minuto y por hora, retención y consultas de historial. Cada caché en un proceso propio. Las cifras que valen para el backend son los **incrementos**, no los totales.

| `cache_size` por conexión | Añadido estable (working set) | Añadido en el pico | Añadido (memoria privada) |
| --- | --- | --- | --- |
| 2 MB (por defecto de SQLite) | +5,3 MB | +7,3 MB | +3,6 MB |
| 1 MB | +3,3 MB | +4,4 MB | +2,2 MB |
| 512 KB | +3,3 MB | +3,7 MB | +2,3 MB |
| 256 KB | +2,9 MB | +2,9 MB | +1,8 MB |

- La memoria no crece en 24 h simuladas con ninguna caché. La base se queda en **27 MB** (estimación anterior: < 50 MB). Un lote de 30 s con sus agregados cuesta ~17 ms.
- **El pico lo da la consulta de 30 días:** ~3 MB de montículo de SQLite con cualquier caché, porque `GROUP BY (ts/cubo)*cubo` ordena en memoria (`temp_store=MEMORY`). Leer las filas en orden de `ts` (la PK) y agrupar en Rust da el mismo resultado con **1,2 MB y 13 ms**, frente a 3,8 MB y 44 ms (caché de 512 KB). Las cuatro consultas (2 h, 7 d, 30 d, 365 d) tardaron ≤ 52 ms, pero con los archivos en la caché de disco de Windows; en frío se mide en la 4.5.
- **Propuesta para la Fase 4:** `cache_size` de 512 KB por conexión y agregación del historial en Rust. Con el backend estable en 35,2 MB (TESTING, «Estabilidad de 3 horas»), quedaría en unos 38–39 MB: dentro de los 40, con poco margen.

## Pendiente

- Tamaño real de la base tras 24 h y tras 7 días de uso.
