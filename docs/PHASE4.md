# SystemPulse — Plan de la Fase 4: Persistencia e historial

> **Estado: aprobado por el usuario el 2026-12-24**, con las recomendaciones de la sección 9 tal cual ([ADR 0008](adr/0008-persistencia-fase-4.md)).

Este documento amplía [PHASE0.md §9 y §12](PHASE0.md) con lo aprendido en las Fases 2 y 3 y con las mediciones previas del 2026-12-18. Los criterios de aceptación de la fase viven aquí. [DATABASE.md](DATABASE.md) sigue siendo el borrador anterior hasta la tarea 4.1; si se contradicen, vale este plan. Con esta fase se cierra el MVP (v0.1.0).

## 1. Punto de partida

- **Lo que hay:** un sampler a 1 Hz que publica cada `Snapshot` por `broadcast`, un *ring buffer* de 300 snapshots (5 min), ajustes en `settings.json` y siete vistas. Al cerrar la app se pierde todo lo medido.
- **Línea base de estabilidad** ([TESTING.md](TESTING.md), «Estabilidad de 3 horas»): backend con 35,2 MB de *working set* y 17,0 MB de memoria privada, sin crecimiento tras la primera hora.
- **Coste de SQLite** ([DATABASE.md](DATABASE.md), «Medición previa de memoria»): +3,3 MB estables con 512 KB de caché por conexión; base de 27 MB con toda la retención.
- **Prueba de uso del usuario (2026-12-18):** una sesión de 8 h 28 min, 30.508 muestras, sin errores ni avisos y cerrada en orden al apagar Windows. Quedaron sin probar la vista Procesos, minimizar y **suspender el equipo**.

### Qué cambia respecto a PHASE0

| PHASE0 decía | Este plan | Motivo |
| --- | --- | --- |
| Tabla `settings` en la base | Se elimina | Desde la 3.12 los ajustes viven en `settings.json`. Dos dueños del mismo dato acaban discrepando |
| `cpu_per_core` como BLOB en cada muestra | Se elimina | Ninguna vista del MVP lo muestra, no se agrega y ocupa espacio en cada fila |
| `process_samples` cada 60 s | Se aplaza (D14) | El MVP (PHASE0 §11) solo incluye el historial de CPU, RAM, disco y red |
| Crudo = solo la media de la ventana | Media **y máximo** (D16) | Con solo la media, un pico de 1 s al 100 % queda como un 20 % |
| El escritor recibe por un `mpsc` acotado | Lee directamente el `broadcast` (D17) | Un hilo y una cola menos, con recuperación si se retrasa |
| `rusqlite_migration` | Migrador propio (D15) | Hoy no es compatible con `rusqlite` 0.44 |
| La media horaria es la media de las medias | Media ponderada por número de muestras | Un minuto con 3 muestras no debe pesar como uno con 60 |

## 2. Qué verá el usuario

- **Vista Historial** (`Ctrl+8`) con rangos de 1 h, 24 h, 7 días y 30 días: CPU, memoria, disco y red, cada una con su media, máximo y percentil 95.
- **Huecos visibles:** si la app estaba cerrada o el equipo suspendido, el gráfico queda en blanco en ese tramo. Nunca un 0 ni una línea que lo cruce.
- **Configuración:** cada cuánto se guarda, cuánto tiempo se conserva y cuánto ocupa.
- **Aviso claro** si el historial no se está guardando, con el motivo.

**Limitación importante:** solo hay historial mientras la app está abierta. Registrar con la ventana cerrada es la D11 (modo bandeja, v0.3). La vista lo dirá en su texto de ayuda.

## 3. Arquitectura

```text
Sampler ──broadcast──┬──► StreamHub ──► ventana            (ya existe)
                     └──► hilo «systempulse-store»
                            1. ventanas de 5 s en memoria (media, máximo, n)
                            2. lote cada 30 s en una transacción
                            3. agregados de 1 min y 1 h
                            4. retención y vacuum
                                     │
                               systempulse.db (WAL)
                                     │ conexión de solo lectura
Vista Historial ◄── get_history ◄── spawn_blocking
```

Módulo nuevo `systempulse_core::store`, sin dependencia de Tauri (ADR 0001):

| Archivo | Responsabilidad |
| --- | --- |
| `store/schema.rs` | Migraciones SQL y su aplicación |
| `store/window.rs` | Acumulador de ventanas: función pura, sin SQLite |
| `store/writer.rs` | El hilo: recibir, agrupar, escribir y vaciar al cerrar |
| `store/rollup.rs` | Agregados de 1 min y 1 h, y retención |
| `store/query.rs` | Lectura para `get_history` |
| `store/mod.rs` | `Store` (arranque, estado y apagado) |

En `src-tauri` solo van el estado y los comandos. Si el historial no puede arrancar, **la app sigue funcionando en tiempo real**.

### Orden de apagado

`close_all` (streams) → `Sampler::shutdown` → `StreamHub::join` → **`Store::join`** → logs.

Al detenerse el sampler se cierra el `broadcast`. `blocking_recv` entrega primero lo que quede y después `Closed`: esa es la señal para guardar la ventana abierta y el último lote. No hace falta un `CancellationToken`. Windows da pocos segundos al apagarse, así que el vaciado debe tardar menos de 1 s.

## 4. Esquema

Tiempos en ms Unix UTC. `ts` es el **inicio** de la ventana, alineado a múltiplos de su duración. Las tablas con clave compuesta son `WITHOUT ROWID`.

| Tabla | Columnas |
| --- | --- |
| `disks` | `id`, `mount_point`, `label`; único `(mount_point, label)` |
| `interfaces` | `id`, `guid` (único), `name` |
| `system_raw` | `ts` (PK), `n`, `cpu_avg`, `cpu_max`, `freq_avg`, `mem_used_avg`, `mem_used_max`, `mem_total`, `commit_avg`, `commit_limit`, `disk_read_avg/max`, `disk_write_avg/max`, `net_rx_avg/max`, `net_tx_avg/max` |
| `disk_raw` | `(disk_id, ts)` (PK), `n`, `read_avg/max`, `write_avg/max`, `used_bytes`, `total_bytes` |
| `net_raw` | `(iface_id, ts)` (PK), `n`, `rx_avg/max`, `tx_avg/max` |
| `*_1m` | Las mismas columnas más el mínimo de CPU y memoria |
| `*_1h` | Como `*_1m` más el p95 de CPU, memoria, disco y red |
| `rollup_state` | Hasta qué minuto y qué hora se ha agregado |

- **Totales de disco y red en `system_raw`:** el máximo de una suma no se puede obtener de los máximos de cada dispositivo, porque no ocurren a la vez. Hay que guardarlo al medir.
- **`NULL` = sin dato.** Las columnas de métricas lo admiten, y las medias ignoran los `NULL` en vez de contarlos como 0.
- **`n` cuenta las muestras de la ventana.** Si un campo tuvo `null` sueltos (PDH con batería), su media usa solo las válidas y al agregar pesa por `n`: una aproximación aceptable, porque el total de CPU ya tiene respaldo.
- **Identidad de una unidad:** letra + etiqueta. Dos pendrives distintos en `E:` no se mezclan si tienen etiquetas distintas. Limitación: renombrar una unidad inicia otra serie. El número de serie del volumen sería más fiable, pero exige más `unsafe`; se deja fuera del MVP.
- **Identidad de una interfaz:** su GUID, que sobrevive a cambios de nombre.

**Configuración:** `journal_mode=WAL`, `synchronous=NORMAL`, `foreign_keys=ON`, `temp_store=MEMORY`, `cache_size=-512`, `auto_vacuum=INCREMENTAL` (antes de crear las tablas) y `busy_timeout`.

## 5. Escritura sin pérdidas silenciosas

La garantía exacta es: **lo que se pierda queda contado, registrado y visible.** No es posible prometer cero pérdidas ante un corte de luz.

| Situación | Qué se pierde | Qué hace la app |
| --- | --- | --- |
| Cierre normal o apagado de Windows | Nada | Guarda la ventana abierta y el último lote |
| La app se cierra a la fuerza | Hasta un lote y la ventana abierta (~35 s con los valores por defecto) | Al volver, agrega lo pendiente y sigue |
| Corte de luz | Lo anterior y quizá las últimas transacciones: con WAL y `NORMAL` no se fuerza el disco en cada una | La base no se corrompe por esto; vuelve a un estado coherente |
| El escritor se retrasa más de 16 snapshots | Nada mientras quepa en el *ring buffer* (300 muestras: 5 min a 1 s) | Recibe `Lagged`, recupera del *ring buffer* sin duplicar por `ts_ms`; lo irrecuperable se cuenta |
| Disco lleno o base bloqueada | Nada durante la primera hora | Conserva los lotes en memoria (máximo 1 h) y reintenta. Después descarta los más antiguos, los cuenta y avisa |
| Base corrupta | El historial anterior deja de verse | Renombra los archivos a `.corrupt-<fecha>`, crea una base nueva y avisa. **Nunca los borra** |
| Base de una versión más nueva de la app | Nada | No la toca: desactiva el historial y lo explica |
| Dos instancias abiertas | Nada | Solo escribe la primera (`File::try_lock` sobre un archivo de bloqueo, de la biblioteca estándar). La segunda muestra tiempo real e historial en lectura |
| El reloj de Windows retrocede | Las ventanas que caigan sobre horas ya guardadas | Conserva la fila existente, cuenta el conflicto y lo registra |
| Suspensión del equipo | Nada: no hubo mediciones | Queda un hueco; no se rellenan los minutos sin muestras |

**Agregados que se recuperan solos:** `rollup_state` guarda hasta dónde se agregó. Al arrancar se procesan los minutos y horas pendientes, y repetir un agregado da el mismo resultado. **La retención nunca borra una fila cruda que aún no se haya agregado.**

**Mantenimiento:** la retención se ejecuta cada hora y borra en tandas pequeñas, para no bloquear las escrituras. El vacuum incremental se hace por partes, no con un `VACUUM` completo.

## 6. Consulta: `get_history`

`get_history(range, device?)` devuelve una rejilla uniforme: inicio, paso y un array por serie, con `null` donde no hay datos. Es más compacto que enviar una hora por punto, y los huecos salen solos.

| Rango | Nivel | Filas leídas | Paso | Puntos por serie |
| --- | --- | --- | --- | --- |
| 1 h | Crudo (5 s) | 720 | 5 s | 720 |
| 24 h | 1 min | 1.440 | 1 min | 1.440 |
| 7 días | 1 min | 10.080 | 10 min | 1.008 |
| 30 días | 1 h | 720 | 1 h | 720 |

- **La agrupación se hace en Rust** sobre filas ordenadas por `ts`, no con `GROUP BY`: en la medición previa bajó de 44 a 13 ms y de 3,8 a 1,2 MB al leer 43.200 filas.
- **Aclaración sobre esa medición:** la consulta de 30 días se probó sobre el nivel de minutos. Con esta tabla, el gráfico de 30 días lee solo 720 filas; las 43.200 se leen para sus estadísticas.
- **Estadísticas:** media ponderada, máximo real y p95. El p95 de un rango **no** se puede calcular a partir de otros p95, así que se obtiene de las filas crudas (1 h) o de minuto (los demás). La vista dirá «p95 de las medias por minuto».
- **Conexión:** se abre para cada consulta y se cierra al terminar, para no retener su caché.
- **Hora en curso:** en 30 días, la hora actual aparece cuando termina. Para lo reciente está el rango de 1 h.

## 7. Vista Historial

- Selector de rango y cuatro gráficos apilados con el eje de tiempo compartido: CPU, memoria, disco y red. Media como línea y máximo como trazo tenue.
- Selector «Todos» o un dispositivo concreto en disco y red.
- Zoom con `dataZoom` **sobre los puntos cargados**; ampliar no pide más detalle. Se registra `DataZoomComponent` en `echarts.ts`, sin dependencia nueva.
- Se recarga al cambiar de rango y cada minuto. El aviso sale de los snapshots que ya llegan, así que con la ventana minimizada no hay consultas (3.8).
- Estados propios: cargando, aún sin datos suficientes, historial desactivado (con motivo) y error con «Reintentar».
- Usa los formatos y unidades de `SettingsStore`.

## 8. Tareas y criterios de aceptación

Un PR por tarea, en este orden.

| ID | Tarea | Criterio de aceptación |
| --- | --- | --- |
| 4.1 | Dependencia `rusqlite`, esquema, migraciones y `DATABASE.md` definitivo | Se aplican sobre una base vacía y sobre una existente con datos; una migración que falla a la mitad no deja cambios; una base más nueva se rechaza sin tocarla; `cargo deny` en verde |
| 4.2 | Hilo escritor: ventanas, lotes, bloqueo de instancia, errores y apagado | 720 snapshots de 5 s producen 720 filas; se prueba cada fila de la tabla de la sección 5 que no necesite hardware; cierre en < 1 s; **puerta de memoria** (abajo) |
| 4.3 | Agregados de 1 min y 1 h | Coinciden con un cálculo de referencia independiente, con `NULL`, huecos y minutos incompletos; interrumpir y repetir da el mismo resultado |
| 4.4 | Retención y vacuum incremental | Con datos sintéticos (solo en la prueba) borra lo que está fuera de plazo y nada sin agregar; el archivo se reduce tras el vacuum |
| 4.5 | `get_history` | Los cuatro rangos en < 200 ms y ≤ 2.000 puntos por serie, con la base llena; se mide también en frío, tras reiniciar el equipo |
| 4.6 | Vista Historial | Los cuatro rangos en la ventana real, con cifras iguales a una consulta SQL independiente; los huecos se ven como huecos; ventana mínima sin recortes; sección activa y `Ctrl+8` |
| 4.7 | Ajustes de almacenamiento | Intervalo (1, 5, 15, 30 y 60 s), retención por nivel y tamaño en disco (base + WAL). Se aplican sin reiniciar; reducir la retención **pide confirmación**, porque borra datos |
| 4.8 | Prueba de 8 h y cierre del MVP | Definición de terminado de PHASE0 §11, ajustada en la sección 10; etiqueta `v0.1.0` **solo con aprobación del usuario** |

**Retención configurable** (por defecto, en negrita): crudo 24 h, **48 h** o 7 días; minuto 7, **30** o 90 días; hora 90 o **365** días. Los mínimos garantizan que los rangos de 1 h a 7 días siempre tengan su nivel. Con la de minuto en 7 días, las estadísticas de 30 días usan las filas de hora, y la vista lo indica.

### Puerta de memoria en la 4.2

Se mide el build de release en cuanto el escritor funcione, no al final de la fase. Estimación: 38–39 MB frente al objetivo de 40 MB.

- **Si cumple,** se sigue.
- **Si no cumple,** se para y se consulta. Opciones, en orden: caché de 256 KB, buscar ahorro en el resto del backend o revisar el ADR 0005 para medir memoria privada, como ya se hace con WebView2. El objetivo no se cambia sin el usuario.

### Para aprender Rust

- **4.1:** transacciones con `Drop` (si no hay `commit`, se deshacen) y `include_str!`.
- **4.2:** propiedad entre hilos, `blocking_recv` y apagado por cierre del canal. **Propuesta:** que el usuario escriba `window.rs`. Es una función pura, pequeña y fácil de probar; yo preparo las pruebas y reviso el resultado.
- **4.3 y 4.5:** iteradores sobre filas de SQLite, *lifetimes* de `Statement` y `Rows`, y `spawn_blocking`.

## 9. Decisiones de la fase

**Aprobadas tal cual el 2026-12-24** y registradas en [ADR 0008](adr/0008-persistencia-fase-4.md).

| ID | Decisión | Recomendación | Alternativa y su coste |
| --- | --- | --- | --- |
| **D14** | Historial de procesos | **Dejarlo fuera del MVP.** Ninguna vista del MVP lo mostraría, sería la tabla con más filas y obligaría a recolectar procesos con la vista cerrada. Modifica el ADR 0006 | Incluirlo respondería a «¿qué programa causó ese pico?», pero exige diseñar además una vista |
| **D15** | Migraciones | **Migrador propio** sobre `user_version`: una función corta con una transacción por versión | `rusqlite_migration` 2.9.0 exige `rusqlite` 0.43 (comprobado el 2026-12-24): habría que usar esa versión y esperar a la librería en cada actualización |
| **D16** | Nivel crudo | **Guardar media y máximo** | Solo la media ocupa menos, pero esconde los picos cortos, que suelen ser lo que se busca |
| **D17** | Entrada del escritor | **Leer el `broadcast`** y recuperar del *ring buffer* si se retrasa | Un `mpsc` acotado necesita otro hilo que lo llene y también hay que decidir qué hacer cuando se llena |

La D11 (registrar con la app cerrada) sigue en la v0.3.

### Dependencia nueva

**`rusqlite` 0.44** con `bundled` (MIT; SQLite es de dominio público). Ya estaba aprobada en el stack; entra ahora porque es cuando se necesita. Incluye SQLite en el ejecutable, sin DLL externa, a cambio de compilar C: la primera compilación será más lenta también en el CI. Las licencias de sus dependencias ya están en la lista blanca de `deny.toml`.

## 10. Pruebas

- **Unitarias:** ventanas, elección de nivel y paso, p95 y migraciones, sin reloj real.
- **Integración:** SQLite en memoria y también **en archivo temporal**, porque WAL, el bloqueo y la recuperación no existen en memoria.
- **Fallos provocados:** disco lleno (`max_page_count`), base bloqueada por otra conexión, archivo corrupto y proceso terminado a mitad de un lote.
- **Ventana real:** script nuevo `verify-history.mjs`, con comparación frente a SQL. Usará una carpeta de datos temporal, para **no tocar nunca el historial del usuario**; la 4.2 añade esa opción solo para pruebas.
- **Suspensión (necesita al usuario, una vez):** suspender el portátil unos minutos con la app abierta. Al volver: sampler en marcha, hueco visible y ningún minuto inventado.

**Cierre (4.8):** 8 h con `measure-stability.ps1`, enchufado, y además:

- Los criterios de tendencia de la prueba de 3 h (< 2 MB/h de memoria privada, < 20 handles/h y < 1 hilo/h).
- Variación del *working set* < 10 % **desde el final de la primera hora**. PHASE0 no excluía el calentamiento, y la medición de 3 h demostró que existe.
- Consumo del ADR 0005 y número de filas igual al esperado.
- La comparación manual con el Administrador de tareas que sigue pendiente en `TESTING.md`.

## 11. Riesgos

| # | Riesgo | Prob. | Impacto | Mitigación |
| --- | --- | --- | --- | --- |
| F4-1 | El backend supera los 40 MB | Media | Medio | Puerta en la 4.2, antes de construir el resto |
| F4-2 | Pérdida de datos no detectada | Media | Alto | Contadores, `Lagged` tratado y pruebas de cada fallo de la sección 5 |
| F4-3 | Un reloj adelantado por error hace que la retención borre datos válidos | Baja | Alto | Si el reloj salta más de un día respecto a la última fila, la retención espera 24 h antes de borrar |
| F4-4 | Consultas lentas con el disco en frío | Media | Medio | Medir en frío en la 4.5; pocas filas por rango |
| F4-5 | Migración futura que dañe el historial | Baja | Alto | Una transacción por versión y pruebas sobre una base con datos |
| F4-6 | Los agregados parecen correctos y no lo son | Media | Alto | Cálculo de referencia escrito aparte, no con el mismo SQL |
| F4-7 | El vaciado tarda y Windows mata la app al apagarse | Baja | Medio | Lotes pequeños y cierre < 1 s, comprobado |

## 12. Qué queda fuera

- Registrar con la app cerrada, inicio con Windows y modo bandeja (D11, v0.3).
- Historial de procesos (D14) y de cada núcleo.
- Exportar y alertas (v0.2); anomalías y diagnósticos (v0.4).
- Rangos personalizados y de más de 30 días. Los datos por hora se guardan un año, así que podrán añadirse después sin perder nada.
- Cifrado de la base: contiene métricas, etiquetas de unidades y nombres de red, protegidos por los permisos de la cuenta de Windows.

**Mejora pequeña detectada por el usuario (2026-12-18), independiente de esta fase:** la vista CPU no explica qué es un procesador lógico ni qué significan P y E. Se propone una ayuda breve en un PR aparte, antes del cierre del MVP.
