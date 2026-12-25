# Arquitectura de SystemPulse

Describe la arquitectura **implementada hoy** y la planificada. El razonamiento completo (alternativas, riesgos, flujo de datos y estrategia de concurrencia) está en [PHASE0.md](PHASE0.md) §4–§9. Las decisiones cerradas están en [docs/adr/](adr/).

_Última actualización: 2026-12-13 (tarea 2.8)._

## Visión general

Hexagonal ligera en tres capas:

```text
┌──────────────────────────────────────────────────────────────┐
│ Frontend Angular 22 (src/)                                   │
│   core/tauri/  ← único punto de contacto con Tauri           │
└───────────────▲───────────────────────────┬──────────────────┘
                │ Channel (push)            │ invoke (petición/respuesta)
┌───────────────┴───────────────────────────▼──────────────────┐
│ src-tauri (paquete `systempulse`, lib `systempulse_lib`)     │
│   arranque, comandos IPC, estado (`State<T>`), CSP           │
│   SIN lógica de negocio                                      │
└───────────────────────────┬──────────────────────────────────┘
                            │ dependencia Rust normal
┌───────────────────────────▼──────────────────────────────────┐
│ crates/systempulse-core (librería, sin Tauri, ADR 0001)      │
│   modelos, recolectores, motor, almacenamiento, análisis     │
└──────────────────────────────────────────────────────────────┘
```

**Regla clave:** `systempulse-core` nunca depende de `tauri`. La impone el compilador: `tauri` no aparece en su `Cargo.toml`.

## Estado por capa

### `crates/systempulse-core`

| Elemento | Estado |
| --- | --- |
| `VERSION` (constante desde `Cargo.toml`) | ✅ Implementado y usado por `ping` |
| `paths`: `data_dir()` y `logs_dir()` (`%LOCALAPPDATA%\SystemPulse`) | ✅ Tarea 1.8. Devuelven `Option` en lugar de hacer `panic` si falta `LOCALAPPDATA` |
| `model`: `Snapshot`, `CpuMetrics`, `MemoryMetrics`, `DiskMetrics` (+ `DiskKind`), `NetworkMetrics`, `ProcessMetrics`, `StaticInfo` | ✅ Tarea 2.1. `Serialize` + `TS`; JSON en `camelCase`; `Option` = no disponible (`null`), nunca 0; unidades base (bytes, B/s, MHz, %). Cada recolector (2.3–2.7) puede ajustar su struct |
| `collect`: `trait Collector`, `SampleContext`, `rate_per_sec` | ✅ Tarea 2.2. Contrato de los recolectores |
| `collect::CpuCollector`, `collect::static_info` | ✅ Tarea 2.3. Uso (`% Processor Time`), frecuencia nominal y frecuencia efectiva estimada por PDH. Desde la 3.10, el uso total tiene un respaldo con `GetSystemTimes` (leído en todos los ciclos) para cuando PDH no da un valor válido, y `totalSource` indica de dónde salió; los contadores de frecuencia son opcionales (`null` si faltan); datos fijos con sysinfo + PDH (base por núcleo, P/E) |
| `collect::MemoryCollector` | ✅ Tarea 2.4. Total, disponible y commit con `GetPerformanceInfo`; archivo de paginación con `EnumPageFilesW` (`null` si falla). No usa sysinfo: su *swap* no es el archivo de paginación |
| `collect::DiskCollector` | ✅ Tarea 2.5. Sobre `sysinfo` `Disks` (feature `disk`): volúmenes con punto de montaje, capacidad, tipo y bytes acumulados de E/S por volumen; las tasas con `rate_per_sec`, guardando la lectura anterior por `id`. La lista se reconstruye en cada muestra. Sin `unsafe` propio |
| `collect::NetworkCollector` | ✅ Tarea 2.6. Interfaces de `GetIfTable2` filtradas por `HardwareInterface`, no filtro NDIS, no loopback y `Up`; `id` = GUID. Tasas con `rate_per_sec`, guardando la lectura anterior por GUID. No usa sysinfo `network` (filtro heurístico, alias renombrable) |
| `collect::ProcessCollector`, `collect::process_detail` | ✅ Tarea 2.7. Todos los procesos con una llamada a `NtQuerySystemInformation` (sin abrirlos): CPU normalizado entre los procesadores lógicos (lectura anterior por PID y hora de creación) y conjunto de trabajo privado. El detalle (ruta, usuario, inicio, padre) se pide aparte; sin permisos llega parcial. No usa sysinfo: sin elevación dejaba a 0 los servicios |
| `collect::pdh`, `collect::power`, `collect::psapi`, `collect::iphlp`, `collect::ntproc` y `collect::systimes` (privados) | ✅ Tareas 2.3, 2.4, 2.6, 2.7 y 3.10. **Únicos módulos con `unsafe`**. `ntproc` recorre la tabla de `NtQuerySystemInformation` comprobando cada límite (búfer reutilizado, `read_unaligned`) y abre procesos para el detalle con handles que se cierran en `Drop`; sus pruebas verifican los campos reservados contra APIs documentadas. `iphlp` lee `GetIfTable2` y libera la tabla con `FreeMibTable` en un `Drop`. `psapi` envuelve `GetPerformanceInfo` y `EnumPageFilesW` (con una función de retorno) y convierte páginas a bytes. `power` lee la base por núcleo (`CallNtPowerInformation` → `MaxMhz`). En `pdh`, `PdhQuery` es dueño del handle y lo cierra en `Drop`; los contadores se identifican con `CounterId`. No es `Send` (lo resolverá el sampler, 2.8) |
| `error`: `CollectError` (`Os`, `Unavailable`) | ✅ Tarea 2.2. `Err` solo si no se produjo nada; los fallos parciales son campos `None` |
| `engine::Sampler`, `engine::SystemSource` | ✅ Tarea 2.8. Hilo `systempulse-sampler` dueño de los recolectores (creados dentro del hilo: PDH no es `Send`); plazos `t0 + N·intervalo` esperados con `recv_timeout` sobre el canal de parada (despierta al instante al apagar); los plazos perdidos se saltan. Publica `Arc<Snapshot>` por `broadcast` y guarda los últimos 300 en un ring buffer (`Mutex` solo sobre el ring). Contadores atómicos (`SamplerStats`). Valores de [ADR 0006](adr/0006-frecuencias-y-retencion.md). Procesos bajo suscripción desde la 2.9 (fila siguiente); configuración en caliente en la 3.9 |
| `engine::Topic`, `engine::TopicSubscription` | ✅ Tarea 2.9. `Sampler::subscribe_topic` devuelve una guarda RAII que cuenta suscriptores por tema con un atómico; el sampler pasa los temas activos en `SampleContext.topics`. `SystemSource` solo crea el recolector de procesos mientras hay suscriptores y lo suelta al quedarse sin ellos. El ring buffer guarda copias sin procesos. |
| `engine::StreamHub`, `engine::SnapshotSink` | ✅ Tarea 3.11. Un hilo `systempulse-streams` lee el broadcast y reparte cada snapshot entre los streams abiertos; cada stream escribe en un `SnapshotSink` (trait del núcleo; `src-tauri` lo implementa con `Channel`). Quien pidió procesos guarda una `TopicSubscription`; a los demás se les envía una copia sin la lista, hecha una sola vez por ciclo. Cancelación explícita con `close(id)` y `close_all()`; un sink que responde `SinkClosed` cierra su stream. El hilo termina cuando el sampler se apaga: por eso el emisor del broadcast no vive en el estado compartido con las `TopicSubscription` |
| `config` | ✅ Tareas 3.12 y 4.7. `Settings` (intervalo, tema, unidades e historial) en `settings.json`: `load` nunca falla (ausente o corrupto → valores por defecto + `warn!`; intervalo fuera de rango → ajustado), `save` valida y escribe de forma atómica (temporal + `sync_all` + `rename`). Errores en `error::ConfigError` |
| `engine::Sampler::set_interval` | ✅ Tarea 3.12. Intervalo por `tokio::sync::watch`, leído al principio de cada ciclo: el plazo programado se respeta y los siguientes se cuentan desde él, sin reiniciar el hilo ni los recolectores |
| `store` | 🔄 Tarea 4.1: `store::open` crea o abre la base, la configura y aplica las migraciones (`store::schema`, una transacción por versión); una base más nueva se rechaza sin tocarla. Tarea 4.2: `Store::spawn(&sampler, config)` guarda en su hilo ventanas de 5 s por lotes de 30 s; `status()` da el estado y lo perdido. Tarea 4.3: `store::rollup` calcula los agregados de 1 min y 1 h después de cada lote. Tarea 4.4: `store::retention` borra cada hora lo que supera su plazo y devuelve el espacio. Tarea 4.5: `store::history` lee un tramo en una rejilla uniforme con su propia conexión de solo lectura. Ver [DATABASE.md](DATABASE.md) |
| `analysis` | ⏳ v0.2+ |

### `src-tauri`

| Elemento | Archivo | Estado |
| --- | --- | --- |
| Arranque (`run()`), registro de comandos y estado | `src/lib.rs` | ✅ |
| `Telemetry` (estado): `Sampler` + `StreamHub` en un `Mutex<Option<…>>` y los datos fijos leídos al arrancar; `ChannelSink` (`SnapshotSink` sobre `Channel<Snapshot>`) | `src/telemetry.rs` | ✅ Tarea 3.11. Arranca en `Builder::manage`; apagado ordenado en `RunEvent::Exit` (antes de vaciar el log) |
| Comandos `get_static_info`, `get_recent`, `subscribe(topics, onSnapshot) -> id`, `unsubscribe(id)`, `get_process_detail(pid)` | `src/commands/telemetry.rs` | ✅ Tarea 3.11. Sustituyen a `ping` y al heartbeat de la 1.7 |
| `SettingsState` (ajustes leídos al arrancar, `Mutex` que ordena las actualizaciones) y comandos `get_settings`, `update_settings(settings)` (valida, guarda y aplica el intervalo en caliente; si algo falla no cambia nada). El sampler arranca con el intervalo guardado | `src/settings.rs`, `src/commands/settings.rs` | ✅ Tarea 3.12 |
| `get_history(range, disk, network)`: llama a `store::history` dentro de `spawn_blocking` | `src/commands/history.rs` | ✅ Tarea 4.5 |
| `get_history_status`: `Store::status()`, o «desactivado» si el historial no arrancó | `src/commands/history.rs` | ✅ Tarea 4.6 |
| `get_history_size`: `store::disk_usage`. `Telemetry::apply` lleva cada cambio de ajustes al sampler y a `Store::configure` | `src/commands/history.rs`, `src/telemetry.rs` | ✅ Tarea 4.7 |
| `set_window_theme(theme)`: tema de la barra de título nativa (`light`, `dark` o `system`) sin ampliar las capabilities | `src/commands/window.rs` | ✅ Tarea 3.1 |
| Cierre de los streams al recargar o navegar (`on_page_load`, `PageLoadEvent::Started`) | `src/lib.rs` | ✅ Tarea 3.11 |
| Logs con `tracing`: archivo diario (14 días) escrito en un hilo aparte, consola en debug, filtro `SYSTEMPULSE_LOG`, hook de `panic`, vaciado en `RunEvent::Exit` | `src/logging.rs`, `src/lib.rs` | ✅ (tarea 1.8) |
| Configuración: ventana 1280×800 (mínimo 960×600), CSP restrictiva, capabilities `core:default` | `tauri.conf.json`, `capabilities/default.json` | ✅ |

### Frontend (`src/`)

| Elemento | Archivo | Estado |
| --- | --- | --- |
| Componente raíz | `app/app.ts` | ✅ Crea `ThemeService` y muestra la ruta activa |
| Rutas de la 3.1: `''` → `overview` dentro del shell; `/dev/styleguide` solo en desarrollo (`canMatch: isDevMode`); ambas con carga diferida | `app/app.routes.ts`, `features/styleguide/` | ✅ Tarea 3.1 |
| Sistema de diseño: tokens `--sp-*` (mixins `light-theme`/`dark-theme`; sin `data-theme`, sigue a `prefers-color-scheme` para no destellar), reset con foco visible y `prefers-reduced-motion`, tipografía (`tabular-nums`) y primitivas (`sp-panel`, `sp-button`, `sp-table`, `sp-unavailable`…) | `src/styles/` | ✅ Tarea 3.1 |
| `ThemeService` (signals `mode` y `resolved`; pone `data-theme` en `<html>`) y `setWindowTheme` (barra nativa). Desde la 3.9, `SettingsStore` le pone el modo guardado | `app/core/theme/`, `app/core/tauri/window-theme.ts` | ✅ Tarea 3.1 |
| `SettingsService` (`get_settings`, `update_settings`, sin estado) y `SettingsStore` (raíz): lo carga el shell; `update(cambio)` guarda en cola, uno tras otro, sobre los ajustes vigentes, y si falla no cambia nada. Expone `units` y `format` (formatos con las unidades elegidas) para que las vistas las lean dentro de sus `computed` | `app/core/tauri/settings.service.ts`, `app/core/stores/settings.store.ts` | ✅ Tarea 3.9 |
| `TelemetryService`: comandos IPC de telemetría, sin estado. `openStream` devuelve un `TelemetryStream` que se puede cerrar incluso antes de que el backend dé su id | `app/core/tauri/telemetry.service.ts` | ✅ Tarea 3.3 |
| Stores: `TelemetryStore` (única suscripción del sistema, precarga, `latest`, `series` y `revision`), `StaticInfoStore` y `ProcessStore` (uno por vista, abre y cierra el stream de procesos) | `app/core/stores/` | ✅ Tarea 3.3 |
| `SeriesBuffer` (circular, `Float64Array`, huecos como `NaN`) y `SeriesGroup` (series con eje de tiempo común; las de dispositivos que desaparecen se descartan al salir de la ventana) | `app/core/series/` | ✅ Tarea 3.3 |
| Tipos generados con `ts-rs` (uno por archivo: `Snapshot.ts`, `CpuMetrics.ts`…) | `app/core/generated/` | ✅ Tarea 2.1. Los escribe `cargo test`; el CI falla si están desactualizados. Fuera de ESLint y Prettier |
| Shell: barra lateral con las 11 secciones (`sections.ts`), plegable (botón y `matchMedia` < 1100 px), atajos `Ctrl+1…8` y `<router-outlet>` del contenido | `app/layout/` | ✅ Tarea 3.2 |
| Vista Historial: pide el tramo al cambiar de rango o dispositivo y cada minuto (el aviso sale de los snapshots, así que minimizada no consulta). `sp-chart` con `historical` añade fechas en el eje y zoom compartido con `[(zoom)]` | `app/features/history/` | ✅ Tarea 4.6 |
| Rutas hijas del shell, cada una con carga diferida: `overview`, `cpu`, `memory`, `storage`, `network`, `processes`, `history`, `settings` (provisionales con `PendingView` hasta tener su vista) y las 3 «Próximamente» con `ComingSoonPage`; `''` redirige a `overview` | `app/app.routes.ts`, `features/` | ✅ Tarea 3.2 |
| Iconos (`<sp-icon>`, trazados de Fluent UI System Icons, MIT) y `PendingView` | `app/shared/icons/`, `app/shared/components/` | ✅ Tarea 3.2 |
| Formatos de métricas (funciones puras y pipes) y componentes SVG: `sp-metric-card`, `sp-sparkline`, `sp-gauge`, `sp-core-grid`, `sp-unavailable`. Reciben valores por `input`; ninguno conoce los stores | `app/shared/pipes/`, `app/shared/components/` | ✅ Tarea 3.4 |
| `sp-chart` (una instancia de ECharts por gráfico, actualizada con `setOption` y liberada al destruirlo; ECharts solo se importa en `echarts.ts`) y `sp-data-table` (scroll virtual de la CDK) | `app/shared/components/` | ✅ Tarea 3.4 |
| Vista general: tarjetas de CPU, memoria, disco y red, y datos del equipo; lee los stores, sin suscripción propia | `app/features/overview/` | ✅ Tarea 3.5 |
| Vistas CPU y Memoria: cifras, gráfico de 60 s o 5 min (`sp-window-toggle`), uso por procesador lógico y marca de las muestras de respaldo (serie `cpu.fallback`); disposición común en `_view-page.scss` | `app/features/cpu/`, `app/features/memory/` | ✅ Tarea 3.6 (primer PR) |
| Vistas Almacenamiento y Red: lista de dispositivos de cada snapshot (aparecen y desaparecen solos), el elegido como `linkedSignal` y su gráfico | `app/features/storage/`, `app/features/network/` | ✅ Tarea 3.6 (segundo PR) |
| Vista Procesos: tabla virtualizada con búsqueda y orden; detalle bajo demanda con `resource()`; el stream de procesos vive lo mismo que la vista | `app/features/processes/` | ✅ Tarea 3.7 |
| Vista Configuración: intervalo, tema, unidades e historial con botones de opción nativos (`ChoiceGroup`); reducir la retención pide confirmación en la propia vista; cada cambio se guarda y se aplica al momento; si el guardado falla, la vista vuelve a marcar el valor guardado y explica el motivo | `app/features/settings/` | ✅ Tareas 3.9 y 4.7 |

## Comunicación frontend ↔ backend

Hay dos patrones, y los dos están probados en la ventana real:

1. **Petición → respuesta** con `invoke('comando', args)`. Lo usan `get_static_info`, `get_recent` y `get_process_detail`, y `get_settings`/`update_settings` (3.12), y `get_history`, `get_history_status` y `get_history_size` (4.5 a 4.7).
2. **Streaming del backend** con `tauri::ipc::Channel<T>`. Es el patrón de la telemetría en tiempo real: el backend empuja los datos y la UI **no** hace polling.
   - Los argumentos en `snake_case` de Rust llegan como `camelCase` en JS (`on_snapshot` → `onSnapshot`).
   - **Ciclo de vida:** `Channel::send` sigue devolviendo `Ok` tras recargar la página aunque nadie escuche. Un error de envío no indica que el frontend se haya ido, así que todo stream necesita una cancelación explícita: `unsubscribe(id)` o, al recargar la página, `on_page_load` cierra todos (tarea 3.11).

## Concurrencia

- **Sampler (tarea 2.8):** un hilo de SO, único dueño de los recolectores y sin `Mutex` a su alrededor, que publica `Arc<Snapshot>` en un `tokio::sync::broadcast` y los guarda en un ring buffer. Plazos fijos con `recv_timeout`: en 10 min a 1 Hz el retraso no crece (ver [TESTING.md](TESTING.md)). El apagado es soltar el emisor del canal de parada y esperar al hilo (`Drop`).
- **Suscripciones por tema (tarea 2.9):** cada vista que necesita procesos guarda una `TopicSubscription`; soltarla (también por un pánico) cancela la suscripción. Sin suscriptores, el recolector de procesos no existe y `SamplerStats::process_samples` no crece. Lo verifican las pruebas unitarias (fuente simulada) y de integración (recolectores reales).
- **Streams hacia la UI (tarea 3.11):** un hilo de reparto (`StreamHub`) con `blocking_recv` sobre el broadcast, en vez de una tarea tokio por suscripción: no hace falta el runtime de tokio en el núcleo y la copia sin procesos se hace una vez por ciclo. Los comandos solo bloquean el `Mutex` del estado lo que dura cada llamada; el hilo de reparto bloquea su lista de streams mientras envía, y `Channel::send` no espera al hilo principal (encola el mensaje). Apagado: `close_all` → `Sampler::shutdown` (los receptores ven `Closed`) → `StreamHub::join`.
- **Pausa con la ventana minimizada (tarea 3.8):** WebView2 no avisa a la página (`visibilitychange` no llega), así que lo decide el backend: `on_window_event` (`Resized` + `is_minimized()`, en el hilo principal) llama a `StreamHub::set_paused`. La pausa vive bajo el mismo `Mutex` que la lista de streams, para que abrir un stream y pausar no se crucen. En pausa: no se envía nada, los streams conservan su id y se sueltan las suscripciones a procesos. El contador `sent` se escribe en el log al pausar y al reanudar. Al volver, `TelemetryStore` detecta el salto de tiempo entre snapshots y rellena las series con `get_recent` (el ring buffer cubre 5 min). No hay deadlock con el hilo principal porque `Channel::send` no lo espera.
- **Historial (tarea 4.2):** el hilo `systempulse-store` lee el `broadcast` del sampler y es el único dueño de la conexión SQLite. Recupera del ring buffer con `RecentSnapshots` si se retrasa. El cierre del canal es su señal de apagado ([ADR 0008](adr/0008-persistencia-fase-4.md)); orden: `close_all` → `Sampler::shutdown` → `StreamHub::join` → `Store::join`.
- **Planificado** (PHASE0 §8): lectores de historial en `spawn_blocking`. (La configuración en caliente con `watch` ya existe desde la 3.12 para el intervalo.)

## Seguridad

- **CSP:** `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost`.
  - Tauri la envía como cabecera HTTP y añade el hash de su propio script de inicialización.
  - Solo se aplica con el frontend embebido, no en `tauri dev`.
  - Verificada con `scripts/check-csp.mjs` (ver [TESTING.md](TESTING.md)).
  - Angular trae activado el *critical CSS inlining*, que mete en `index.html` un `<style>` y un `<script>` en línea; Tauri les añade nonce y hash, y con un nonce en `style-src` el navegador **ignora `'unsafe-inline'`** y bloquea los estilos de los componentes. Por eso `angular.json` lo desactiva (`optimization.styles.inlineCritical: false`, tarea 3.1) y `scripts/check-csp.mjs` falla si `style-src` lleva nonce o hash.
- **Sin privilegios:** la app corre como usuario estándar y no usa drivers de kernel (ADR 0002).
- **`unsafe` prohibido por defecto** (`[workspace.lints]`). Solo se permite en `collect/pdh.rs`, `collect/power.rs`, `collect/psapi.rs`, `collect/iphlp.rs`, `collect/ntproc.rs` y `collect/systimes.rs` (y en el futuro, DXGI) con `#![allow(unsafe_code)]` y un comentario `// SAFETY:` en cada bloque.

## Estructura del repositorio (actual)

```text
systempulse/
├─ Cargo.toml              # workspace: members crates/*, src-tauri; lints; deps compartidas
├─ rust-toolchain.toml     # stable + rustfmt + clippy
├─ rustfmt.toml, deny.toml
├─ .cargo/config.toml     # variables de ts-rs (carpeta de salida, u64 como number)
├─ crates/systempulse-core/src/{lib.rs, paths.rs, error.rs, model/, collect/}
├─ crates/systempulse-core/{tests/{cpu,memory,disk,network,process,sampler}.rs, examples/{cpu,memory,disk,network,process,sampler}_probe.rs, benches/cycle.rs}
├─ src-tauri/
│  ├─ Cargo.toml, build.rs, tauri.conf.json, capabilities/, icons/
│  └─ src/{main.rs, lib.rs, logging.rs, commands/{mod.rs, system.rs}}
├─ src/                    # Angular: app/, app/core/{tauri, generated}/, index.html, styles.scss
├─ public/
├─ scripts/                # verificación por CDP, medición de consumo y comparación de CPU, memoria, discos, red y procesos (ver TESTING.md)
├─ docs/                   # BRIEF, PHASE0, PHASE3, REQUIREMENTS, ARCHITECTURE, ROADMAP, DATABASE, TESTING, adr/, setup-check.ps1
├─ .github/workflows/ci.yml
├─ README.md, CHANGELOG.md, CLAUDE.md, LICENSE-MIT, LICENSE-APACHE
└─ package.json, angular.json, tsconfig*.json, eslint.config.js, .prettierrc
```

La estructura objetivo completa está en PHASE0 §6.

## Dependencias actuales

| Dependencia | Dónde | Motivo |
| --- | --- | --- |
| `tauri` 2.13, `tauri-build` 2.8 | src-tauri | Shell de escritorio e IPC (stack acordado) |
| `systempulse-core` (ruta) | src-tauri | Núcleo propio |
| `thiserror` 2 | systempulse-core | Errores tipados (`CollectError`) sin `Box<dyn Error>` (tarea 2.2). Ya estaba en el árbol |
| `tokio` 1.54 (solo `sync`) | systempulse-core | `broadcast` para publicar cada `Arc<Snapshot>` a varios receptores (tarea 2.8). Sin runtime ni macros: el sampler es un `std::thread` y el runtime lo pone Tauri. Ya estaba en el árbol por Tauri |
| `criterion` 0.8 (desarrollo, sin features por defecto) | systempulse-core | Benchmark del ciclo de muestreo (tarea 2.10): calentamiento, muchas iteraciones, intervalo de confianza y comparación con la ejecución anterior. Sin `rayon` ni `plotters` (informes HTML con gráficos): 22 crates, todos solo de desarrollo |
| `sysinfo` 0.40 (`system`, `disk`) | systempulse-core | Modelo de CPU, núcleos, versión de Windows, hostname, RAM total (tarea 2.3); volúmenes, capacidad, tipo y E/S por volumen (feature `disk`, tarea 2.5). Ni la memoria (2.4), ni la red (2.6), ni los procesos (2.7) salen de sysinfo. Exige Rust 1.95 |
| `windows` 0.62 (`Wdk_System_SystemInformation`, `Win32_NetworkManagement_IpHelper`, `_Ndis`, `Win32_Security`, `Win32_System_Performance`, `_Power`, `_ProcessStatus`, `_Threading`, `_WindowsProgramming`) | systempulse-core (solo Windows) | PDH y `CallNtPowerInformation` (tarea 2.3); `GetPerformanceInfo` y `EnumPageFilesW` (tarea 2.4); `GetIfTable2` (tarea 2.6); `NtQuerySystemInformation`, `QueryFullProcessImageNameW` y el token del proceso (tarea 2.7). Misma versión que ya usa sysinfo: solo se compilan módulos nuevos del mismo crate |
| `serde` 1 (`derive`), `ts-rs` 12 | systempulse-core | Serialización a JSON para el IPC y generación de los tipos TS (tarea 2.1). `serde_json` solo en pruebas |
| `tracing` 0.1, `tracing-subscriber` 0.3, `tracing-appender` 0.2 | src-tauri | Logs estructurados, filtro por nivel, archivo rotativo sin bloquear (tarea 1.8). `tracing-subscriber` también recoge los logs de Tauri (crate `log`) |
| Angular 22, RxJS, tslib | frontend | Stack acordado |
| `@tauri-apps/api` 2.13 | frontend | `invoke` y `Channel` |
| `@tauri-apps/cli` 2.13 (dev) | npm | CLI de Tauri, con versión fijada en el lockfile |
| ESLint 10, angular-eslint 22, typescript-eslint 8.75, Prettier 3, Vitest 5 (dev) | npm | Calidad (tarea 1.5) |

Cada dependencia nueva se justifica y entra en la fase en que se necesita (PHASE0 §3).
