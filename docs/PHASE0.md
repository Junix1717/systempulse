# SystemPulse — Fase 0: Investigación y planificación

Dec 12, 2026 · @Damián

## Resumen ejecutivo

SystemPulse es viable en Windows 11 con el stack propuesto (Rust + Tauri 2 + Angular + SQLite + ECharts), siempre como usuario estándar y sin drivers de kernel. Aun así, tres de los requisitos no se pueden cumplir del todo con APIs oficiales: la temperatura de CPU, la frecuencia real de la CPU en cada momento y la temperatura de GPU en algunos fabricantes.

Decisiones clave que propongo:

- **Workspace de Cargo con un crate `systempulse-core` sin dependencia de Tauri.** Contiene recolectores, modelos, almacenamiento y análisis. Así puede probarse, medirse con benchmarks y reutilizarse (por ejemplo, desde una CLI).
- **Un único hilo muestreador que produce un `Snapshot` inmutable por ciclo**, distribuido a UI, persistencia y alertas mediante canales. Ningún componente vuelve a consultar el sistema por su cuenta.
- **Suscripción por vista:** la lista de procesos y el detalle por núcleo solo se recolectan y envían cuando alguna vista los pide.
- **sysinfo como fuente principal y el crate `windows` (PDH/DXGI) para lo que sysinfo no cubre bien** en Windows: frecuencia efectiva, GPU y contadores de disco por unidad física.
- **SQLite con downsampling por niveles** (crudo → 1 min → 1 h) y escritura por lotes en WAL.
- **Sin drivers de kernel (WinRing0, PawnIO) en el MVP.** Romperían el principio de mínimo privilegio, y Defender marca WinRing0 como driver vulnerable.
- **El mayor consumo de memoria será WebView2, no Rust.** Lo mitigamos pausando la UI al minimizar y midiendo desde la Fase 1.

El MVP cubre Overview, CPU, Memoria, Almacenamiento, Red, Procesos, un Historial básico y Settings mínimos. GPU, alertas, anomalías, diagnósticos y exportación quedan para la v0.2+.

## 1. Análisis de viabilidad técnica

Casi todos los requisitos se pueden cubrir sin privilegios de administrador. Los que no se pueden cubrir así son sensores de hardware que en Windows solo exponen drivers de kernel o SDK propietarios.

| Req. | Viabilidad | Fuente de datos | Limitación principal |
| --- | --- | --- | --- |
| RF-01 Dashboard | Alta | Agregado del `Snapshot` | Ninguna técnica; el reto es de diseño |
| RF-02 CPU | Alta / parcial | sysinfo (uso total y por núcleo, modelo); PDH `\Processor Information(_Total)\% Processor Performance` (frecuencia efectiva) | sysinfo en Windows devuelve la frecuencia base, no la frecuencia turbo instantánea. La temperatura de CPU no está disponible sin driver de kernel |
| RF-03 Memoria | Alta | sysinfo (RAM, swap); `GetPerformanceInfo` / `GlobalMemoryStatusEx` (commit charge = memoria virtual) | El "swap" de sysinfo en Windows es el pagefile y no equivale exactamente a "memoria comprometida" del Administrador de tareas |
| RF-04 Almacenamiento | Alta | sysinfo `Disks` (capacidad, tipo, `Disk::usage()` para E/S); PDH `PhysicalDisk` como alternativa | E/S por volumen frente a disco físico: hay que decidir qué mostramos. Las unidades de red y las extraíbles aparecen y desaparecen |
| RF-05 Red | Alta | sysinfo `Networks` (rx/tx acumulados, MAC, IP) | Windows lista muchas interfaces virtuales (Hyper-V, VPN, loopback): hace falta un filtro |
| RF-06 Procesos | Alta / parcial | sysinfo `Processes` | Los procesos protegidos o de SYSTEM niegan parte de la información (ruta, línea de comandos) sin admin. El CPU % de sysinfo es por núcleo: hay que normalizarlo dividiendo entre el número de núcleos, como hace el Administrador de tareas |
| RF-07 GPU | Media | PDH `GPU Engine` y `GPU Adapter Memory` (independiente del fabricante, WDDM ≥ 2.0); DXGI (adaptador, VRAM); NVML opcional (NVIDIA) | La temperatura no es universal: NVML la da en NVIDIA; en AMD e Intel depende del driver o de SDK en C++ |
| RF-08 Historial | Alta | SQLite local | Dimensionar volumen y retención (sección 9) |
| RF-09 Alertas | Alta | Motor de reglas sobre el `Snapshot` | Evitar alertas intermitentes: usar histéresis y duración mínima |
| RF-10 Anomalías | Alta (estadística) | EWMA, z-score robusto (mediana/MAD) sobre el historial | El ML es probablemente innecesario; se evalúa con datos reales |
| RF-11 Diagnóstico | Media-alta | Reglas deterministas con evidencia enlazada | Calidad limitada por las señales disponibles; sin causas "inventadas" |
| RF-12 Exportación | Alta | Consultas SQLite + `csv` / `serde_json` | Ninguna |
| RF-13 Configuración | Alta | Tabla `settings` en SQLite o archivo JSON en `%APPDATA%` | Validar rangos (p. ej. frecuencia mínima de 500 ms) |

Requisitos no funcionales: el objetivo de bajo consumo es realista para el backend (menos de 1 % de CPU y unas decenas de MB). La ventana WebView2 consumirá bastante más y es donde hay que medir y optimizar.

## 2. Evaluación del stack tecnológico

Mantengo el stack principal. Planteo dos cuestionamientos (Angular y la idea de "bajo consumo") y un ajuste de alcance (sensores).

| Componente | Veredicto | Versión de referencia | Comentario |
| --- | --- | --- | --- |
| Rust | Mantener | stable actual | Ideal para recolección eficiente y para aprender concurrencia segura |
| Tauri | Mantener | 2.x ([blog](https://v2.tauri.app/ko/blog/)) | Binario pequeño. El sistema de capabilities/permissions encaja con el mínimo privilegio. En Windows usa WebView2 |
| Angular + TS | Mantener, con matiz | 22.x ([endoflife.date](https://endoflife.date/angular)) | v21 eliminó zone.js por defecto; v22 consolida signals. Desde v22 hay una versión mayor al año, así que la siguiente (v23) llega en junio de 2027 |
| SQLite | Mantener | vía `rusqlite` (bundled) | Embebido, sin servicio, perfecto para series temporales locales con un buen esquema |
| Apache ECharts | Mantener | 5.x / 6.x | Buen rendimiento con canvas, modo oscuro, `dataZoom` para el historial. Importar de forma modular (`echarts/core`) |
| Git + GitHub | Mantener | — | Añadir GitHub Actions con runner `windows-latest` |

### Cuestionamiento 1 — Angular frente a frameworks más ligeros

Svelte o SolidJS producirían un bundle más pequeño y menos trabajo de reconciliación por cada tick. Aun así, la diferencia real es pequeña si usamos Angular moderno: zoneless, signals, `OnPush` implícito y gráficos actualizados fuera del ciclo de detección de cambios. Angular aporta más al portafolio y tiene una estructura más rígida, que viene bien para un proyecto largo. **Recomendación: mantener Angular** y medir el coste de render en la Fase 3.

### Cuestionamiento 2 — "Bajo consumo" con una WebView

Una app Tauri en Windows ejecuta varios procesos `msedgewebview2.exe`. Solo la UI ya puede sumar 80–200 MB de RAM, aunque el backend Rust se quede en 15–30 MB. Propongo que el requisito se mida por separado:

- **Backend (motor):** objetivo < 1 % de CPU promedio a 1 Hz y < 40 MB de RSS.
- **UI visible:** objetivo < 3 % de CPU en Overview a 1 Hz.
- **UI minimizada u oculta:** las actualizaciones a la UI se detienen; solo sigue el motor si la persistencia está activa.
- **Opcional, v0.3:** modo bandeja que destruye la ventana y conserva solo el motor.

### Ajuste 3 — Sensores de hardware

Las temperaturas de CPU y placa base en Windows requieren un driver de kernel. LibreHardwareMonitor dependía de WinRing0, que Defender empezó a marcar en marzo de 2025 como driver vulnerable (CVE-2020-14979, [Microsoft](https://support.microsoft.com/windows/security/threat-malware-protection/microsoft-defender-antivirus-alert-vulnerabledriver-winnt-winring0)). Propongo dejar fuera la temperatura de CPU y mostrar "No disponible sin driver" de forma explícita. Evaluaríamos PawnIO u otra integración opcional solo después de la v1.

## 3. Librerías recomendadas

Cada dependencia entra solo en la fase en que se necesita. Las marcadas como opcionales requieren tu aprobación cuando lleguemos a ellas.

### Backend (Rust)

| Crate | Fase | Para qué | Por qué esta y no otra |
| --- | --- | --- | --- |
| `tauri` 2 | 1 | Shell de escritorio, IPC, ventana, bandeja | Stack acordado; `tauri::ipc::Channel` sirve para streaming ordenado al frontend |
| `sysinfo` ([docs](https://docs.rs/sysinfo/latest/sysinfo/)) | 2 | CPU, memoria, discos, red, procesos | Multiplataforma, mantenida (0.40.x), con features de Cargo para compilar solo lo necesario. Desde 0.35 `multithread` (rayon) viene desactivado por defecto, y lo mantendremos así |
| `windows` (Microsoft) | 2 / 5 | PDH (frecuencia efectiva, disco físico, GPU), DXGI (adaptadores), `GetPerformanceInfo` | Bindings oficiales; sysinfo ya lo usa internamente, así que no añade una cadena nueva de dependencias |
| `tokio` | 2 | Runtime async (canales, timers) | Tauri ya lo incluye; usaremos `tauri::async_runtime` en vez de crear otro runtime |
| `serde` + `serde_json` | 1 | Serialización IPC y exportación JSON | Estándar de facto |
| `thiserror` | 2 | Errores tipados en `systempulse-core` | Errores explícitos por módulo, sin `Box<dyn Error>` en la API pública |
| `tracing` + `tracing-subscriber` + `tracing-appender` | 1 | Logs estructurados con rotación en `%LOCALAPPDATA%` | Permite medir la duración de cada recolección (spans) |
| `rusqlite` (feature `bundled`) | 4 | Acceso a SQLite | Síncrono y simple, encaja con un hilo escritor dedicado. `sqlx` aporta async y verificación de queries en compilación, pero añade complejidad que aquí no compensa |
| `rusqlite_migration` | 4 | Migraciones de esquema versionadas | Ligera y basada en `user_version` de SQLite |
| `ts-rs` | 2 | Generar tipos TypeScript desde structs Rust | Un único contrato de datos, sin duplicarlo a mano. `tauri-specta` es más ambicioso pero menos estable |
| `csv` | 5 | Exportación CSV | Estándar, con streaming |
| `nvml-wrapper` (opcional) | 5 | Temperatura, VRAM y uso de GPU NVIDIA | Solo si hay GPU NVIDIA; carga `nvml.dll` dinámicamente y degrada sin errores si no existe |
| `criterion` (dev) | 6 | Benchmarks de recolectores | Medición estadística reproducible |

### Frontend (Angular)

| Paquete | Fase | Para qué | Comentario |
| --- | --- | --- | --- |
| `@tauri-apps/api` | 1 | `invoke`, `Channel`, eventos | Obligatorio |
| `echarts` (importación modular) | 3 | Gráficos | Propongo un componente envoltorio propio en lugar de `ngx-echarts`: unas 60 líneas, control total sobre `setOption` y `resize`, y sin depender del ritmo de releases de terceros |
| `@angular/cdk` | 3 | Virtual scroll para la tabla de procesos, overlays, a11y | Sin Angular Material: queremos un aspecto propio de app de escritorio, no Material Design |
| Vitest (vía Angular CLI) | 1 | Pruebas unitarias | Runner por defecto de Angular moderno |
| `angular-eslint` + Prettier | 1 | Calidad de código | — |
| Playwright (opcional) | 6 | Pruebas E2E de la UI contra un backend real | Solo si el tiempo lo permite |

### Herramientas

`rustfmt`, `clippy` (con `-D warnings` en CI), `cargo-deny` (licencias y advisories), GitHub Actions (`windows-latest`) y Conventional Commits para los mensajes de commit.

## 4. Arquitectura propuesta

La arquitectura es hexagonal ligera: un núcleo Rust independiente del framework, una capa de adaptación Tauri y un frontend Angular que solo consume contratos tipados.

### Capas

1. **`systempulse-core` (crate de librería, sin Tauri).**
   - `model`: structs del dominio (`Snapshot`, `CpuMetrics`, `ProcessInfo`…), serializables y con tipos TS generados.
   - `collect`: un trait `Collector` por recurso y sus implementaciones para Windows (`sysinfo` + `windows`).
   - `engine`: el `Sampler` (bucle de muestreo), un `RingBuffer` en memoria (últimos \~5 min) y el bus de distribución.
   - `store`: repositorio SQLite (escritor por lotes, consultas, retención, downsampling).
   - `analysis` (v0.2): reglas de alertas, detectores de anomalías, generador de diagnósticos.
   - `config`: esquema de configuración con validación.
2. **`src-tauri` (crate binario, la app).** Hace el arranque (`setup`), los comandos `#[tauri::command]` y el puente del bus a `Channel`. También el estado compartido (`tauri::State`), la bandeja y las capabilities. No contiene lógica de negocio.
3. **Frontend Angular.**
   - `core/`: `TelemetryService` (un único punto de contacto con Tauri), stores basados en signals y tipos generados.
   - `shared/`: componentes reutilizables (`metric-card`, `sparkline`, `chart`, `data-table`, `gauge`).
   - `features/`: una carpeta por vista (overview, cpu, memory…), cargada de forma diferida.

### Contratos clave

- **`trait Collector`**: `fn collect(&mut self, ctx: &SampleContext) -> Result<Self::Output, CollectError>`. Cada recolector guarda su estado previo (contadores acumulados) para calcular deltas y tasas.
- **`Snapshot`**: `{ ts_ms, cpu, memory, disks, networks, processes?: Option<…>, gpu?: Option<…> }`. Es inmutable y se comparte con `Arc<Snapshot>`, sin copias.
- **Suscripciones**: el frontend declara qué necesita (`subscribe({ topics: ["system", "processes"], interval_ms })`). El motor recolecta procesos solo si hay suscriptores para ese tema.
- **Comandos IPC**: `get_static_info`, `subscribe` / `unsubscribe`, `get_history(range, resolution, metrics)`, `get_process_detail(pid)`, `get_settings` / `update_settings`. En v0.2: `export(...)`, `list_alerts(...)`.

### Decisiones explícitas

- **Push frente a pull:** usamos push desde el backend con `Channel`. Hacer polling con `invoke` desde la UI duplicaría temporizadores y perdería el orden de los mensajes.
- **Tipos generados:** los tipos TS salen de Rust con `ts-rs`, nunca se escriben a mano. Un test en CI verifica que están actualizados.
- **Sin datos simulados en producción.** Para las pruebas usamos implementaciones falsas del trait `Collector` (test doubles), que solo viven en `#[cfg(test)]` y en fixtures. Esto respeta tu regla 7: el simulador nunca sustituye a las métricas reales.

## 5. Diagrama de componentes

&#91;embedded content: componentes de SystemPulse · 3 capas sobre las APIs del sistema\]

El núcleo no conoce Tauri. La capa `src-tauri` solo traduce comandos y reenvía snapshots, y el frontend habla con el backend únicamente a través de `TelemetryService`. El análisis (línea discontinua) llega en v0.2 y se conecta al mismo bus, sin tocar los recolectores.

## 6. Estructura de directorios

El repositorio es un workspace de Cargo con el frontend Angular en la raíz. Es el layout que espera la CLI de Tauri 2 y separa con claridad el núcleo de la app.

```text
systempulse/
├─ Cargo.toml                  # [workspace] members = ["crates/*", "src-tauri"]
├─ crates/
│  └─ systempulse-core/
│     ├─ src/
│     │  ├─ lib.rs
│     │  ├─ model/            # Snapshot, CpuMetrics, ProcessInfo… (+ ts-rs)
│     │  ├─ collect/          # trait Collector + cpu.rs, memory.rs, disk.rs, network.rs, process.rs, gpu.rs
│     │  │  └─ windows/       # PDH, DXGI (cfg(windows))
│     │  ├─ engine/           # sampler.rs, ring_buffer.rs, bus.rs, subscriptions.rs
│     │  ├─ store/            # schema.rs, migrations/, writer.rs, queries.rs, retention.rs
│     │  ├─ analysis/         # (v0.2) alerts/, anomaly/, diagnostics/
│     │  ├─ config.rs
│     │  └─ error.rs
│     ├─ tests/               # pruebas de integración (recolección real + SQLite en memoria)
│     └─ benches/             # criterion
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ tauri.conf.json
│  ├─ capabilities/default.json  # permisos mínimos
│  ├─ icons/
│  └─ src/
│     ├─ main.rs
│     ├─ lib.rs              # builder, setup, plugins
│     ├─ commands/           # system.rs, history.rs, settings.rs
│     ├─ bridge.rs           # bus → tauri::ipc::Channel
│     └─ state.rs
├─ src/                        # Angular
│  ├─ app/
│  │  ├─ core/                # telemetry.service.ts, stores/, tauri/, generated/ (tipos ts-rs)
│  │  ├─ shared/              # components/, pipes/ (bytes, rate), directives/
│  │  ├─ layout/              # shell, sidebar, titlebar
│  │  └─ features/            # overview/, cpu/, memory/, gpu/, storage/, network/, processes/, history/, diagnostics/, alerts/, settings/
│  └─ styles/                 # tokens.scss (temas claro/oscuro), typography, layout
├─ docs/                       # REQUIREMENTS, ARCHITECTURE, ROADMAP, DATABASE, TESTING (+ adr/)
├─ .github/workflows/ci.yml
├─ angular.json  package.json  tsconfig.json
├─ README.md  CLAUDE.md  CHANGELOG.md
└─ deny.toml  rustfmt.toml  .editorconfig
```

Propongo añadir `docs/adr/` (Architecture Decision Records). Cada decisión importante, como «sin drivers de kernel» o «rusqlite frente a sqlx», queda en un archivo corto con contexto y alternativas. Ayuda a aprender y suma mucho en un portafolio.

## 7. Flujo de recopilación y visualización

&#91;embedded content: flujo de métricas · tiempo real, persistencia, historial bajo demanda y alertas\]

El sistema se consulta una sola vez por ciclo. El snapshot resultante llega a la UI (columna 1), al escritor SQLite (columna 2) y, en v0.2, a las alertas (columna 4). El historial (columna 3) no pasa por el bus: la vista History lo pide bajo demanda y recibe la serie ya reducida a la resolución adecuada.

Detalles del ciclo:

1. El temporizador despierta al sampler en `t0 + N·intervalo`.
2. El sampler refresca solo lo que algo necesita: sistema siempre; procesos solo si hay suscriptores.
3. Cada recolector calcula tasas a partir de su lectura anterior (bytes/s, % de CPU).
4. Se construye el `Snapshot`, se guarda en el ring buffer y se publica.
5. El puente UI envía por `Channel` al ritmo de la vista. El store de Angular añade el punto a una ventana de 60 s y el componente de gráfico llama a `setOption` fuera de la detección de cambios.
6. Al abrir una vista se piden primero los snapshots del ring buffer, así los gráficos no arrancan vacíos.

## 8. Estrategia de concurrencia

Un productor y varios consumidores desacoplados. Las llamadas al sistema operativo, que son bloqueantes, viven en un hilo propio, y todo lo demás se comunica por canales con capacidad acotada.

| Tarea | Tipo | Comunicación | Motivo |
| --- | --- | --- | --- |
| Sampler | Hilo de SO dedicado (`std::thread`) | Publica `Arc<Snapshot>` en un `tokio::sync::broadcast` | sysinfo y PDH son síncronos; no deben bloquear el runtime async ni el hilo de la UI |
| Puente UI | Tarea tokio por suscripción | Recibe del broadcast y envía por `Channel` | Puede aplicar su propio *throttling* (p. ej. 1 Hz aunque el motor muestree más rápido) |
| Escritor SQLite | Hilo de SO dedicado | `mpsc` acotado; inserta por lotes cada N s en una transacción | `rusqlite::Connection` no es `Sync`; un único escritor evita bloqueos de SQLite |
| Lectores de historial | `spawn_blocking` con su propia conexión de solo lectura | Respuesta al `invoke` | En modo WAL, las lecturas no bloquean al escritor |
| Motor de alertas (v0.2) | Tarea tokio | Broadcast | Evalúa reglas sobre cada snapshot |
| Retención y downsampling | Tarea periódica dentro del hilo escritor | Temporizador interno | Evita competir por la escritura |

Principios:

- **Backpressure explícito.** Si la UI va lenta, `broadcast` descarta snapshots viejos (`RecvError::Lagged`), y es lo correcto: solo importa el más reciente. La persistencia no puede perder datos en silencio: si su cola se llena, registra un aviso y el lote agrega los datos.
- **Configuración en caliente** mediante `tokio::sync::watch`: el sampler lee el intervalo actual en cada ciclo sin reiniciarse.
- **Apagado ordenado** con un `CancellationToken`. Al cerrar la app, el escritor vacía el último lote antes de salir.
- **Temporización con deadline, no con `sleep(intervalo)`.** Así el retraso no se acumula: el ciclo N empieza en `t0 + N·intervalo`.
- **Intervalo mínimo de 500 ms.** sysinfo necesita dos lecturas separadas por `MINIMUM_CPU_UPDATE_INTERVAL` para calcular el uso de CPU.
- **Nada de `Mutex` alrededor de `System`.** El sampler es el único dueño de los recolectores (ownership exclusivo). Es un buen caso para aprender cómo Rust evita *data races* en tiempo de compilación.

Conceptos de Rust que aparecerán aquí: ownership y `move` en closures de hilos, `Send`/`Sync`, `Arc`, canales, `async`/`await`, y la diferencia entre trabajo bloqueante y async.

## 9. Estrategia de almacenamiento

Guardamos las series en tres resoluciones con retención decreciente y escribimos por lotes. Con los valores por defecto propuestos, la base debería estabilizarse por debajo de \~50 MB (estimación que validaremos en la Fase 4).

### Niveles de resolución

| Nivel | Resolución | Retención por defecto | Contenido | Filas/día aprox. |
| --- | --- | --- | --- | --- |
| Crudo | Intervalo de almacenamiento (por defecto 5 s; configurable de 1 a 60 s) | 48 h | Media de los snapshots de la ventana (ADR 0006) | 17.280 por tabla |
| Minuto | 1 min | 30 días | avg / min / max por métrica | 1.440 |
| Hora | 1 h | 365 días | avg / min / max / p95 | 24 |

El downsampling se ejecuta en el hilo escritor: cada minuto agrega el minuto anterior y cada hora la hora anterior. La retención borra por rangos de `ts` usando el índice. Un `VACUUM` incremental semanal recupera el espacio libre.

### Esquema inicial (borrador)

- `system_samples(ts INTEGER PK, cpu_total REAL, cpu_freq_mhz REAL, cpu_per_core BLOB, mem_used INTEGER, mem_total INTEGER, commit_used INTEGER, commit_limit INTEGER, swap_used INTEGER)`. `cpu_per_core` va empaquetado como array de `f32`: evita una fila por núcleo y por muestra.
- `disk_samples(ts, disk_id, read_bps, write_bps, used_bytes, total_bytes)`. PK `(disk_id, ts)`.
- `net_samples(ts, iface_id, rx_bps, tx_bps, rx_total, tx_total)`. PK `(iface_id, ts)`.
- `process_samples(ts, pid, name_id, cpu_pct, mem_bytes)`. Solo el top 10 por CPU y el top 10 por RAM cada 60 s, retenidos 7 días. Guardar todos los procesos a cada tick multiplicaría el volumen por unas 300.
- Tablas de dimensión: `disks`, `interfaces`, `process_names`. Normalizan los textos repetidos.
- `*_1m` y `*_1h`: las mismas columnas con `avg/min/max`.
- `settings(key TEXT PK, value TEXT)` y, en v0.2, `alerts`, `alert_rules`, `anomalies`.
- Timestamps en `INTEGER` (ms Unix UTC). La zona horaria se aplica solo en la UI.

### Configuración de SQLite

- `journal_mode=WAL`, `synchronous=NORMAL`, `temp_store=MEMORY`, `foreign_keys=ON`.
- Tablas `WITHOUT ROWID` cuando la PK es compuesta.
- Una inserción por lote cada 15–30 s dentro de una transacción: menos fsync, menos CPU y menos desgaste del SSD.
- Ruta: `%LOCALAPPDATA%\SystemPulse\systempulse.db`. Nada sale del equipo.
- Migraciones versionadas con `user_version`, aplicadas al arrancar.

### Consultas de historial

El backend elige el nivel según el rango pedido: hasta 2 h, crudo; hasta 7 días, minuto; más, hora. Además limita la respuesta a unos 2.000 puntos por serie, que es lo útil para un gráfico. Así el IPC y ECharts nunca reciben cientos de miles de puntos.

## 10. Riesgos y limitaciones técnicas

El riesgo de mayor impacto es el consumo de la WebView. El más probable es que las métricas no coincidan exactamente con las del Administrador de tareas. Ninguno de los dos bloquea el proyecto.

| # | Riesgo / limitación | Prob. | Impacto | Mitigación |
| --- | --- | --- | --- | --- |
| R1 | WebView2 consume más RAM y CPU que el backend y compromete el "bajo consumo" | Alta | Alto | Medirlo por separado desde la Fase 1; pausar la UI cuando la ventana está oculta; agrupar los mensajes IPC; gráficos con `animation: false` |
| R2 | Temperatura de CPU no disponible sin driver de kernel | Cierta | Medio | Mostrar "No disponible" de forma explícita; documentarlo en README y ADR; reevaluar después de la v1 |
| R3 | La frecuencia de CPU de sysinfo es la base, no la actual | Cierta | Bajo | Usar PDH `% Processor Performance` × frecuencia base, como hace el Administrador de tareas |
| R4 | Valores distintos a los del Administrador de tareas (CPU de procesos, memoria "en uso", commit) | Alta | Medio | Definir cada métrica en `docs/REQUIREMENTS.md` y validar contra el Administrador de tareas y Resource Monitor como prueba manual de aceptación |
| R5 | Procesos protegidos con acceso denegado | Cierta | Bajo | Mostrar los campos parciales con un indicador; nunca pedir elevación automáticamente |
| R6 | Temperatura y uso de GPU varían según fabricante y driver | Media | Medio | PDH como base universal (WDDM ≥ 2.0); NVML opcional; degradación explícita |
| R7 | La lista de procesos (300+) a 1 Hz satura IPC y render | Media | Medio | Suscripción solo con la vista abierta; virtual scroll; envío de diferencias (*delta*) si la medición lo justifica |
| R8 | Crecimiento de la base de datos o desgaste del SSD | Baja | Medio | Downsampling, escritura por lotes, retención configurable, tamaño visible en Settings |
| R9 | Instancias de contadores PDH localizadas por idioma del SO | Media | Medio | Usar `PdhAddEnglishCounterW`, que acepta las rutas en inglés en cualquier idioma de Windows |
| R10 | Curva de aprendizaje de Rust (lifetimes, async) que ralentice las fases 2–4 | Alta | Medio | Tareas pequeñas; explicación de conceptos en cada paso; evitar abstracciones genéricas prematuras |
| R11 | Defender o SmartScreen avisan sobre un instalador sin firma | Alta | Bajo | Esperable en un proyecto personal; documentarlo; evaluar firma de código en la Fase 7 |
| R12 | Cambios de API en sysinfo (versiones 0.x con cambios incompatibles frecuentes) | Media | Bajo | Fijar la versión; aislar sysinfo detrás del trait `Collector` |

## 11. Alcance exacto del MVP (v0.1)

El MVP es un monitor en tiempo real con historial básico, construido con métricas reales y estable durante horas. Corresponde a las Fases 1–4 más una configuración mínima.

### Incluido

- **Overview:** tarjetas de CPU, RAM, disco y red con sparklines de los últimos 60 s, más el uptime y la información del sistema.
- **CPU:** uso total, uso por núcleo (cuadrícula), frecuencia efectiva, modelo, núcleos físicos y lógicos, y un gráfico de 60 s.
- **Memoria:** total, usada, disponible, %, commit (usada/límite), pagefile y gráfico.
- **Almacenamiento:** unidades con nombre, letra, tipo (SSD/HDD/extraíble), capacidad, usado, libre y lectura/escritura en B/s.
- **Red:** interfaces activas (con filtro de virtuales), velocidad de subida y bajada, totales desde el arranque y gráfico.
- **Procesos:** tabla virtualizada con nombre, PID, CPU % normalizado y memoria; búsqueda, ordenamiento y un panel de detalle (ruta, usuario, inicio, padre) con los campos permitidos.
- **Historial:** persistencia de CPU, RAM, disco y red con niveles crudo/1 min/1 h, rangos de 1 h, 24 h, 7 d y 30 d, y retención automática.
- **Settings:** frecuencia de actualización, intervalo de almacenamiento, retención, tema claro/oscuro y unidades (binarias o decimales, bits o bytes para la red).
- **Base de calidad:** CI en Windows, pruebas unitarias y de integración del núcleo, logs y documentación de los 8 archivos.

### Excluido del MVP (orden propuesto para después)

1. v0.2: Alertas (RF-09) y Exportación CSV/JSON (RF-12).
2. v0.3: GPU vía PDH/DXGI y NVML opcional (RF-07); modo bandeja.
3. v0.4: Anomalías estadísticas (RF-10) y Diagnósticos (RF-11). Necesitan semanas de historial real para calibrarse, por eso van después.
4. v1.0: Fase 6 completa (optimización y pruebas de larga duración) y Fase 7 (instalador).

Las vistas GPU, Diagnostics y Alerts aparecen en la navegación del MVP desactivadas, con la etiqueta "Próximamente". Así la estructura de la UI queda definida desde el principio.

### Definición de terminado del MVP

- La app funciona 8 h seguidas sin fallos ni crecimiento sostenido de memoria (variación de RSS < 10 %).
- Con la UI visible en Overview a 1 Hz: backend < 1 % de CPU promedio; app completa < 3 %.
- Las métricas de CPU total, RAM usada y red no se desvían más de ±3 puntos porcentuales (o ±5 %) de las del Administrador de tareas, en una comparación manual documentada.
- `cargo test`, `clippy -D warnings` y las pruebas de Angular pasan en CI.

## 12. Roadmap detallado

Las Fases 1–4 (el MVP) están desglosadas en tareas pequeñas y verificables; las Fases 5–7 van a nivel de entregable y se detallarán al llegar. Cada tarea termina con pruebas en verde y un commit propuesto, y cada fase con tu aprobación.

### Fase 1 — Configuración del entorno

| ID | Tarea | Depende de | Criterio de aceptación |
| --- | --- | --- | --- |
| 1.1 | Verificar toolchain: rustup stable (MSVC), VS Build Tools (C++), WebView2, Node LTS, Angular CLI 22, Tauri CLI 2 | — | Un script `docs/setup-check` lista las versiones; todas cumplen el mínimo |
| 1.2 | Inicializar Git y el repositorio en GitHub; `.gitignore`, `.editorconfig`, licencia | 1.1 | Primer commit en `main`; protección de rama opcional |
| 1.3 | Crear el workspace de Cargo + `systempulse-core` vacío | 1.2 | `cargo build` y `cargo test` pasan |
| 1.4 | Crear el proyecto Angular (zoneless, standalone, SCSS) y la app Tauri 2 apuntando a él | 1.3 | `cargo tauri dev` abre una ventana con Angular |
| 1.5 | Herramientas de calidad: rustfmt, clippy, cargo-deny, ESLint, Prettier, Vitest | 1.4 | `npm run lint`, `npm test` y `cargo clippy -- -D warnings` pasan en limpio |
| 1.6 | CI en GitHub Actions (windows-latest): lint, test y build | 1.5 | El pipeline sale en verde en un PR |
| 1.7 | Comando `ping` y `Channel` de prueba que envía un contador real del backend cada segundo | 1.4 | La UI muestra el valor que cambia; queda probado el streaming |
| 1.8 | Logs con tracing a archivo rotativo | 1.4 | Se crea el log en `%LOCALAPPDATA%\SystemPulse\logs` |
| 1.9 | Primera versión de README, CLAUDE.md, docs/\* y CHANGELOG | 1.2 | Los 8 archivos existen con contenido inicial |
| 1.10 | Línea base de consumo de la app vacía (RSS y CPU de cada proceso) | 1.7 | Valores registrados en `docs/TESTING.md` |

### Fase 2 — Motor de recopilación

| ID | Tarea | Depende de | Criterio de aceptación |
| --- | --- | --- | --- |
| 2.1 | Modelos de dominio + generación de tipos TS con ts-rs | 1.3 | Los tipos se generan en `src/app/core/generated`; un test de CI detecta si están desactualizados |
| 2.2 | Trait `Collector`, `SampleContext` y errores con thiserror | 2.1 | Compila; documentado con rustdoc |
| 2.3 | Recolector de CPU (sysinfo) + frecuencia efectiva (PDH) | 2.2 | Prueba de integración: uso entre 0 y 100, núcleos igual a `available_parallelism`, frecuencia > 0 |
| 2.4 | Recolector de memoria (sysinfo + `GetPerformanceInfo`) | 2.2 | used ≤ total; commit ≤ límite; contraste manual con el Administrador de tareas |
| 2.5 | Recolector de discos (capacidad + E/S como tasa) | 2.2 | Al copiar un archivo de 1 GB aumenta la escritura de la unidad correcta |
| 2.6 | Recolector de red (tasas + filtro de interfaces virtuales) | 2.2 | Una descarga se refleja en rx de la interfaz activa |
| 2.7 | Recolector de procesos (CPU normalizado, memoria, detalle bajo demanda) | 2.2 | La suma de CPU de los procesos ≈ CPU total (±10 %); acceso denegado sin pánico |
| 2.8 | Sampler con temporización por deadline, broadcast y ring buffer | 2.3–2.7 | Ejecutado 10 min a 1 Hz: sin retraso acumulado > 50 ms; el ring buffer conserva los últimos N snapshots |
| 2.9 | Suscripciones por tema (procesos solo si hay suscriptores) | 2.8 | Sin suscriptores, el recolector de procesos no se ejecuta (verificado con métricas internas) |
| 2.10 | Benchmark de un ciclo completo | 2.8 | Un ciclo sin procesos < 5 ms y con procesos < 30 ms (objetivo inicial, se ajusta con los datos) |

### Fase 3 — Interfaz y tiempo real

| ID | Tarea | Depende de | Criterio de aceptación |
| --- | --- | --- | --- |
| 3.1 | Sistema de diseño: tokens claro/oscuro, tipografía, densidad, barra de título propia | 1.4 | Una página de muestra con todos los componentes en ambos temas |
| 3.2 | Shell: sidebar con las 11 secciones, rutas lazy, atajos de teclado | 3.1 | La navegación funciona; las vistas no disponibles aparecen como "Próximamente" |
| 3.3 | `TelemetryService` + stores con signals (suscripción ligada al ciclo de vida de la vista) | 2.9 | Al salir de Procesos llega el `unsubscribe` al backend |
| 3.4 | Componentes compartidos: metric-card, sparkline, chart (envoltorio de ECharts), gauge, data-table | 3.1 | Pruebas unitarias; el chart actualiza sin recrear la instancia |
| 3.5 | Vista Overview | 3.3, 3.4 | Muestra datos reales a 1 Hz; < 3 % de CPU en total |
| 3.6 | Vistas CPU, Memoria, Almacenamiento y Red | 3.5 | Cada vista cubre lo listado en el MVP |
| 3.7 | Vista Procesos con virtual scroll, búsqueda, orden y detalle | 3.3, 2.7 | 500 filas sin saltos visibles (> 50 fps al hacer scroll) |
| 3.8 | Pausa al minimizar u ocultar la ventana | 3.3 | Con la ventana minimizada no hay tráfico IPC (verificado en logs) |
| 3.9 | Settings mínimos (intervalo, tema, unidades) con aplicación en caliente | 3.3 | El cambio de intervalo se aplica sin reiniciar |

### Fase 4 — Persistencia e historial

| ID | Tarea | Depende de | Criterio de aceptación |
| --- | --- | --- | --- |
| 4.1 | Esquema + migraciones + `docs/DATABASE.md` | 2.1 | Las migraciones se aplican sobre una base vacía y sobre una existente |
| 4.2 | Hilo escritor con lotes y WAL | 4.1, 2.8 | 1 h a 5 s produce 720 filas en `system_samples` sin pérdidas |
| 4.3 | Downsampling a 1 min y 1 h | 4.2 | Los agregados coinciden con un cálculo de referencia en las pruebas |
| 4.4 | Retención + vacuum incremental | 4.3 | Con datos sintéticos de prueba (solo en el test) se borran las filas fuera de la retención |
| 4.5 | Comando `get_history` con selección de nivel y límite de puntos | 4.3 | Una consulta de 30 días responde en < 200 ms con ≤ 2.000 puntos por serie |
| 4.6 | Vista History: selector de rango, gráficos con dataZoom, estadísticas (avg/max/p95) | 4.5, 3.4 | Funciona en 1 h, 24 h, 7 d y 30 d |
| 4.7 | Settings de almacenamiento y retención + tamaño de la base visible | 4.4 | Los cambios se aplican en el siguiente ciclo de retención |
| 4.8 | Prueba de estabilidad de 8 h y cierre del MVP (tag v0.1.0) | 4.1–4.7 | Se cumple la definición de terminado del MVP (sección 11) |

### Fases 5–7 (a nivel de entregable)

| Fase | Entregables | Depende de | Criterio de aceptación |
| --- | --- | --- | --- |
| 5a — Alertas y exportación (v0.2) | Reglas con umbral + duración + histéresis, notificaciones nativas, historial de alertas, export CSV/JSON | Fase 4 | Una alerta "CPU > 90 % durante 30 s" se dispara una vez y se resuelve sola; los exports abren en Excel y en un validador JSON |
| 5b — GPU (v0.3) | PDH GPU Engine/Adapter Memory, DXGI, NVML opcional | Fase 3 | El uso coincide con el del Administrador de tareas (±5 pp); sin GPU compatible, la vista degrada sin errores |
| 5c — Anomalías y diagnósticos (v0.4) | EWMA y z-score robusto por métrica y hora del día; reglas de diagnóstico con evidencia y nivel de confianza | 5a + ≥ 2 semanas de historial | Cada diagnóstico separa "Observado" (con métricas enlazadas) de "Posible causa" |
| 6 — Optimización y calidad | Perfilado (criterion, Windows Performance Analyzer), revisión de concurrencia, pruebas de integración, prueba de 72 h | Fase 5 | Se cumplen los objetivos de consumo; la prueba de 72 h termina sin fallos |
| 7 — Distribución | Instalador NSIS/MSI vía Tauri bundler, capturas, README profesional, v1.0.0 | Fase 6 | Una instalación limpia en una VM con Windows 11 funciona sin pasos manuales |

## 13. Preguntas y decisiones pendientes

Las decisiones 1–4 bloquean el inicio de la Fase 1; el resto puede esperar a su fase. Para cada una dejo mi recomendación.

- [x] **D1 — Estructura en workspace con `systempulse-core` separado.** Recomendado: sí. **Aprobada el 2026-12-12** ([ADR 0001](adr/0001-workspace-core-separado.md)).
- [x] **D2 — Temperatura de CPU fuera de alcance (sin drivers de kernel).** Recomendado: sí, con un aviso visible en la UI. **Aprobada el 2026-12-12** ([ADR 0002](adr/0002-sin-temperatura-cpu.md)).
- [x] **D3 — Alcance del MVP (sección 11)**, con GPU, alertas y exportación en v0.2–0.3. ¿Lo aceptas o quieres alertas básicas dentro del MVP? **Aprobado tal cual el 2026-12-12** ([ADR 0003](adr/0003-alcance-mvp.md)).
- [x] **D4 — Hardware de desarrollo.** ¿Qué CPU y GPU (NVIDIA, AMD, Intel) tienes? ¿Usas Windows 11 en español? Condiciona las pruebas de GPU y de PDH localizado. **Resuelta el 2026-12-12:** único equipo, portátil con i7-1255U (híbrida), Intel Iris Xe, 16 GB, NVMe 512 GB, Windows 11 Home en-US (es-MX instalado). NVML fuera mientras no haya hardware NVIDIA. Detalle en `CLAUDE.md` › Entorno de desarrollo.
- [x] **D5 — Objetivos de consumo** (backend < 1 % CPU y < 40 MB; app completa < 3 % CPU con la UI visible). ¿Te parecen adecuados? **Aprobada el 2026-12-13** ([ADR 0005](adr/0005-objetivos-de-consumo.md)).
- [x] **D6 — Frecuencias por defecto:** UI a 1 s y almacenamiento a 5 s, con retención 48 h / 30 d / 365 d. **Aprobada el 2026-12-13** ([ADR 0006](adr/0006-frecuencias-y-retencion.md)), con un cambio: el nivel crudo guarda la **media** de la ventana de 5 s, no un valor instantáneo. Además: *ring buffer* de 300 snapshots y procesos a 1 s solo con suscriptores.
- [x] **D7 — Componente propio para ECharts frente a `ngx-echarts`.** Recomendado: propio. **Aprobada el 2026-12-14:** envoltorio propio; sparklines y gauge en SVG ([ADR 0007](adr/0007-interfaz-fase-3.md)).
- [x] **D8 — Barra de título personalizada** (sin marco nativo) para un aspecto de app especializada. Requiere manejar arrastre y botones, y conviene conservar los *snap layouts* de Windows 11. ¿La quieres desde la Fase 3? **Resuelta el 2026-12-14:** barra nativa en el MVP, con el tema sincronizado ([ADR 0007](adr/0007-interfaz-fase-3.md)).
- [x] **D9 — Idioma de la interfaz:** ¿inglés (como los nombres de navegación del brief), español, o i18n desde el inicio? **Resuelta el 2026-12-14:** español, sin i18n en el MVP ([ADR 0007](adr/0007-interfaz-fase-3.md)).
- [x] **D10 — Licencia del repositorio** (MIT, Apache-2.0 o propietaria) y si será público desde el primer commit. **Aprobada el 2026-12-12:** dual MIT OR Apache-2.0, público desde el primer commit ([ADR 0004](adr/0004-licencia-y-repo-publico.md)).
- [ ] **D11 — Inicio con Windows y modo bandeja.** ¿Debe la app registrar métricas en segundo plano aunque la ventana esté cerrada? Esto afecta a la utilidad del historial.
- [ ] **D12 — Firma de código del instalador** (Fase 7): tiene coste y puede posponerse.
- [x] **D13 — Unidades por defecto:** binarias (GiB, como Windows) o decimales (GB), y bits/s o bytes/s para la red. **Resuelta el 2026-12-14:** como el Administrador de tareas, binarias rotuladas «GB» y red en bits/s ([ADR 0007](adr/0007-interfaz-fase-3.md)).
