# CLAUDE.md — SystemPulse

Instrucciones permanentes para el agente de desarrollo. Fuentes de verdad: [docs/BRIEF.md](docs/BRIEF.md) (requisitos y metodología) y [docs/PHASE0.md](docs/PHASE0.md) (análisis técnico de la Fase 0); además, los planes aprobados de la Fase 3 ([docs/PHASE3.md](docs/PHASE3.md)) y de la Fase 4 ([docs/PHASE4.md](docs/PHASE4.md)). Si este archivo y esos documentos se contradicen, avisar al usuario antes de actuar.

## Proyecto

SystemPulse es una app de escritorio para monitorear, analizar y diagnosticar los recursos del equipo, como alternativa moderna al Administrador de tareas de Windows. Tiene dos objetivos: ser una herramienta real de uso personal y de portafolio, y servir para que el usuario aprenda Rust, programación de sistemas, concurrencia y arquitectura.

**Repositorio:** https://github.com/Junix1717/systempulse (público), rama `main`. Titular del copyright: Jose Araya. Identidad de Git configurada **solo en este repo** (`git config --local`) con el email noreply de GitHub; la configuración global del equipo tiene el email personal, así que nunca cambiar ni saltarse la identidad local. `gh` tiene sesión iniciada (cuenta `Junix1717`) y está configurado como gestor de credenciales de Git (`gh auth setup-git`).

## Estado actual y cómo retomar

_Actualizado: 2026-12-25._

**Fase 1 terminada** (10 de 10 tareas, PRs #1–#6). **Fase 2 terminada** (10 de 10 tareas, PRs #7–#16; cierre con pruebas manuales en el PR #17, `889467e`). **Fase 3 terminada** (12 de 12 tareas, PRs #18–#31; estabilidad y pruebas intermitentes en el PR #32, `cf43fee`). **Fase 4: plan aprobado por el usuario el 2026-12-24** en [docs/PHASE4.md](docs/PHASE4.md), con D14–D17 en [ADR 0008](docs/adr/0008-persistencia-fase-4.md) (PR #33, `30a1745`); 7 de 8 tareas: 4.1 (PR #34, `281808b`), 4.2 (PR #35, `7d155c8`), 4.3 (PR #36, `b109424`), 4.4 (PR #37, `9bf00bb`), 4.5 (PR #38, `c2c1310`), 4.6 (PR #39, `ddaf6d9`) y 4.7, hecha en la rama `feat/storage-settings` (PR pendiente); la siguiente es la 4.8, el cierre del MVP. Plan de la Fase 3 aprobado por el usuario el 2026-12-14 en [docs/PHASE3.md](docs/PHASE3.md) (tareas, arquitectura del frontend, diseño, tiempo real, criterios de aceptación, pruebas y riesgos), con las decisiones D7, D8, D9 y D13 en [ADR 0007](docs/adr/0007-interfaz-fase-3.md). Detalle por tarea, con commits y PRs, en [docs/ROADMAP.md](docs/ROADMAP.md).

| Fase 3 — Tarea (en orden de ejecución) | Estado | Dónde |
| --- | --- | --- |
| 3.10 Respaldo del uso de CPU con `GetSystemTimes` | ✅ | PR #19 (`6f088c0`) |
| 3.11 Puente Tauri (sampler, streams, comandos IPC) | ✅ | PR #20 (`5c2722b`) |
| 3.1 Sistema de diseño | ✅ | PR #21 (`d75f093`) |
| 3.2 Shell | ✅ | PR #22 (`63e3590`) |
| 3.3 `TelemetryService` + stores | ✅ | PR #23 (`569db8a`) |
| 3.4 Componentes compartidos | ✅ | PR #24 (`ea8a407`) |
| 3.5 Overview + consumo exigido | ✅ | PR #25 (`6543409`) |
| 3.6 Vistas CPU, Memoria, Almacenamiento y Red | ✅ | PR #26 (`c05b7d7`) y PR #27 (`970b11e`) |
| 3.7 Vista Procesos | ✅ | PR #28 (`7ebefa3`) |
| 3.8 Pausa con la ventana minimizada | ✅ | PR #29 (`ef85138`) |
| 3.12 Intervalo en caliente + `settings.json` | ✅ | PR #30 (`a1d3938`) |
| 3.9 Settings | ✅ | PR #31 (`7503029`) |

**Al retomar, en este orden:**


1. Si hay un PR abierto (`gh pr list`): si el CI está en verde y el usuario lo aprueba, fusionarlo (squash + borrar la rama), cambiar a `main` y hacer `git pull --ff-only`. Después poner en ROADMAP y en la tabla de arriba el número del PR y el commit de la fusión (en el primer commit de la tarea siguiente: no hay push directo a `main`).
2. Seguir con la primera tarea ⏳ de la Fase 4 en `docs/ROADMAP.md`, con los criterios de aceptación de `docs/PHASE4.md` §8. Cada dependencia nueva se justifica antes de añadirla; cada recolector confirma su definición de métrica en `docs/REQUIREMENTS.md` y se contrasta con el Administrador de tareas. **Validación automática primero** (pedido del usuario, 2026-12-13): comparar con las mismas fuentes del sistema (PDH, WMI, Win32) mediante scripts como `scripts/memory-compare.ps1` y pruebas de integración; pedir capturas manuales solo si es indispensable, y agrupadas en una sola petición.
3. En la Fase 3, cualquier cambio de IPC, CSP o ciclo de vida se verifica en la ventana real por CDP (ver Pruebas y calidad). El consumo se **exige** en la 3.5 antes de construir el resto de vistas.

**Flujo de trabajo y aprobaciones (acordado con el usuario):**

- Rama por tarea (`feat/…`, `ci/…`, `docs/…`) → checks locales en verde → commit (Conventional Commits, con el trailer `Co-Authored-By` de Claude) → push → PR con descripción en inglés → CI en verde → **fusionar solo con aprobación del usuario**, con squash y `--delete-branch`.
- No hacer push directo a `main` salvo que el usuario lo pida.
- Proponer el commit al terminar una tarea (regla 12). El usuario suele aprobar con «haz commit y push» o «fusiona».
- Comunicación con el usuario en **español**; explicar los conceptos de Rust de cada tarea (regla 14).
- Instalar software, aceptar licencias o cambiar configuración global (por ejemplo, de Git) solo con permiso explícito.

## Entorno de desarrollo (D4)

Único equipo de desarrollo y de pruebas (confirmado el 2026-12-12):

| Componente | Valor |
| --- | --- |
| CPU | Intel Core i7-1255U, híbrida: 2 P-cores (4 hilos) + 8 E-cores = 10 núcleos / 12 hilos, base 1,7 GHz, turbo ~4,7 GHz |
| GPU | Intel Iris Xe integrada (sin GPU dedicada) |
| RAM | 16 GB |
| Disco | 1 SSD NVMe de 512 GB |
| SO | Windows 11 Home, build 26300, idioma en-US (paquete es-MX instalado) |

Pautas que se derivan:

- **Mediciones de consumo** (tareas 1.10, 3.5, 4.8, Fase 6): siempre con el portátil enchufado y el mismo plan de energía; anotar ambas condiciones en `docs/TESTING.md`.
- **CPU híbrida:** la frecuencia efectiva y la carga por núcleo varían mucho entre P y E. No asumir núcleos homogéneos. Investigar en la tarea 2.3 si se pueden distinguir P/E, sin prometerlo.
- **PDH:** usar siempre `PdhAddEnglishCounterW`. Como el SO está en inglés, R9 no aparece por sí solo; se verificó con Windows en es-MX el 2026-12-14 (`scripts/locale-check.ps1`). Repetir esa prueba si cambia la forma de abrir contadores PDH.
- **GPU (v0.3):** solo se puede validar PDH `GPU Engine`/`GPU Adapter Memory` y DXGI. Mostrar memoria dedicada **y** compartida. La temperatura de GPU no está disponible en este equipo. **`nvml-wrapper` queda fuera** mientras no haya hardware NVIDIA para probarlo (regla 6).
- **Almacenamiento:** un solo disco físico. La aparición y desaparición de unidades se prueba con un pendrive USB (`examples/disk_watch.rs`; superada el 2026-12-14).
- **Windows 11 Home:** no hay Hyper-V ni Windows Sandbox. La VM limpia de la Fase 7 necesitará VirtualBox o VMware. Si la build 26300 es Insider, validar la v1.0 también en una build estable.

## Rol y metodología (BRIEF §7)

Actuar como ingeniero de software sénior, arquitecto de sistemas y mentor técnico. El usuario participa activamente y quiere entender cada decisión.

1. No implementar todo el proyecto de una sola vez.
2. Dividir cada fase en tareas pequeñas y verificables.
3. Explicar las decisiones técnicas importantes.
4. Justificar la incorporación de cada dependencia nueva.
5. Priorizar código mantenible sobre soluciones innecesariamente complejas.
6. Ejecutar las pruebas después de implementar cada funcionalidad.
7. No usar datos simulados como sustituto permanente de métricas reales.
8. No ocultar errores ni limitaciones técnicas.
9. No hacer cambios arquitectónicos importantes sin consultar.
10. No avanzar a la siguiente fase sin aprobación del usuario.
11. No eliminar archivos ni sobrescribir cambios existentes sin autorización.
12. Proponer commits descriptivos al terminar tareas relevantes (Conventional Commits).
13. Mantener actualizada la documentación del proyecto.
14. Explicar los conceptos de Rust relevantes en cada implementación.

Además: cuestionar las propuestas del usuario cuando haya alternativas técnicamente superiores, y consultar antes de modificar el stack principal.

## Stack

| Capa | Tecnología |
| --- | --- |
| Backend | Rust (stable, toolchain MSVC; `rust-version` mínimo 1.95, el que exige sysinfo 0.40 (Tauri 2.13 pide 1.92)) |
| Escritorio | Tauri 2 (WebView2 en Windows). CLI como devDependency de npm (`@tauri-apps/cli`): usar `npm run tauri dev` / `npm run tauri build`, no `cargo install tauri-cli` |
| Frontend | Angular 22 + TypeScript (zoneless, standalone, signals, SCSS) |
| Base de datos | SQLite vía `rusqlite` (feature `bundled`) |
| Gráficos | Apache ECharts, importación modular (`echarts/core`) |
| SO objetivo | Windows 11 |
| CI | GitHub Actions, runner `windows-latest` |

## Decisiones técnicas (PHASE0)

> Las marcadas con **[Dn]** dependen de una decisión pendiente; tratarlas como propuesta hasta que el usuario la confirme.

### Arquitectura

- Hexagonal ligera en tres capas:
  1. **`crates/systempulse-core`** — librería sin dependencia de Tauri: `model`, `collect`, `engine`, `store`, `analysis` (v0.2+), `config`, `error`. Aprobado (D1, [ADR 0001](docs/adr/0001-workspace-core-separado.md)): `systempulse-core` **nunca** depende de `tauri`. No dividir el núcleo en más crates sin consultar.
  2. **`src-tauri`** (paquete `systempulse`, librería `systempulse_lib`, solo escritorio: sin `staticlib`/`cdylib` ni código de móvil) — solo arranque, comandos `#[tauri::command]`, puente bus → `tauri::ipc::Channel`, estado, bandeja y capabilities. **Sin lógica de negocio.**
  3. **Frontend Angular** — `core/` (`TelemetryService` como único punto de contacto con Tauri, stores con signals, tipos generados), `shared/`, `layout/`, `features/` (una carpeta por vista, carga diferida).
- Workspace de Cargo con el frontend Angular en la raíz (layout esperado por la CLI de Tauri 2). Estructura completa en PHASE0 §6.
- Registrar las decisiones importantes como ADR cortos en `docs/adr/`.

### Contratos

- **Implementado en la 2.2** (`systempulse_core::collect` y `::error`): `trait Collector { type Output; fn collect(&mut self, ctx: &SampleContext) -> Result<Self::Output, CollectError> }`; `SampleContext { now: Instant, ts_ms: u64 }` (reloj monotónico para tasas, reloj de pared para el `Snapshot`); `CollectError::{Os { api, code }, Unavailable { what, reason }}`. **`Err` solo si no se pudo producir nada**; un fallo parcial es `Ok` con el campo a `None` + `warn!`. Despacho estático (el sampler guarda cada recolector con su tipo o genérico, no `Box<dyn>`); `Send` lo exige el sampler, no el trait. Las tasas de contadores acumulados se calculan con `collect::rate_per_sec` (`None` en la primera lectura, si el contador retrocede o si no pasó tiempo).

- `trait Collector { fn collect(&mut self, ctx: &SampleContext) -> Result<Self::Output, CollectError> }`. Cada recolector guarda su lectura anterior para calcular deltas y tasas.
- `Snapshot` inmutable por ciclo, compartido como `Arc<Snapshot>`: `{ ts_ms, cpu, memory, disks, networks, processes?, gpu? }`.
- **Push, no pull:** el backend envía por `Channel`; la UI no hace polling con `invoke`.
- **Suscripción por tema:** procesos y detalle por núcleo solo se recolectan si alguna vista está suscrita.
- Comandos IPC: `get_static_info`, `get_recent`, `subscribe(topics, onSnapshot) -> id`/`unsubscribe(id)`, `get_process_detail(pid)` (implementados en la 3.11, `src-tauri/src/commands/telemetry.rs`), `get_settings`/`update_settings` (3.12, `src-tauri/src/commands/settings.rs`), `get_history(range, disk, network)` y `get_history_status` (4.5 y 4.6) y `get_history_size` (4.7) (`src-tauri/src/commands/history.rs`).
- **Tipos TS generados desde Rust con `ts-rs`** en `src/app/core/generated`; nunca escribirlos a mano. Los escribe `cargo test` (configuración en `.cargo/config.toml`: carpeta de salida y `TS_RS_LARGE_INT = "number"`, porque el JSON envía los `u64` como `number`). Tras cambiar un struct del modelo, ejecutar `cargo test` y commitear los `.ts`: el CI falla si están desactualizados. Están excluidos de ESLint y Prettier.
- **Convenciones del modelo** (`systempulse_core::model`): JSON en `camelCase`; `Option` = «no disponible» (llega como `null`), nunca 0; unidades base (bytes, bytes/s, MHz, % de 0 a 100); timestamps en ms Unix UTC; los datos fijos van en `StaticInfo`, no en cada `Snapshot`.

### Fuentes de datos

- `sysinfo` como fuente principal (features mínimas; `multithread` desactivado). Versión fijada y aislada tras `Collector`.
- Crate `windows` para lo que sysinfo no cubre bien: PDH (frecuencia efectiva = `% Processor Performance` × base, disco físico, GPU), DXGI, `GetPerformanceInfo` (commit).
- Contadores PDH siempre con `PdhAddEnglishCounterW` (independiente del idioma del SO).
- **Implementado en la 2.3** (validado solo en el i7-1255U con Windows 11 Home 26300; no generalizar): el uso de CPU (total y por procesador lógico) sale de PDH `% Processor Time`, recortado a 0–100, igual que el «Uso» del Administrador de tareas (error medio 1,3 puntos). **No** usar `% Processor Utility`: escala por la frecuencia y se separó hasta 18 puntos con la CPU por debajo de su base. Dos frecuencias: `nominal_freq_mhz` = PDH `Processor Frequency (_Total)`, la «Velocidad» del Administrador de tareas (no refleja turbo ni throttling); `effective_freq_mhz` = `% Processor Performance (_Total)` × **media** de las bases por núcleo, una **estimación** que solo vale como indicio de turbo o throttling. La base por núcleo sale de `CallNtPowerInformation` → `MaxMhz` (PDH `Processor Frequency` baja a ratos y no sirve como base). Los contadores de frecuencia son opcionales: si faltan, el campo es `null`. `StaticInfo.per_core_base_mhz` distingue P/E. El `unsafe` vive solo en `collect/pdh.rs` (`PdhQuery` con `Drop`) y `collect/power.rs`. Validación: `cpu_probe`, `scripts/cpu-load.ps1` y `scripts/cpu-compare.ps1` (procedimiento en `docs/TESTING.md`).
- **Respaldo del uso total (tarea 3.10, ADR 0007):** `collect/systimes.rs` (`unsafe`) lee `GetSystemTimes` en **todos** los ciclos, para que su delta cubra el mismo intervalo que PDH. `choose_total` usa PDH si es válido y, si no, el respaldo. `CpuMetrics.total_source` (`pdh` / `systemTimes` / `null`) dice de dónde salió. El uso por núcleo **no** tiene respaldo. Con ambos válidos se separan de media 0,6–0,85 puntos enchufado (máximo 2,0) y 0,9–1,75 con batería, con atípicos sueltos de hasta 17 puntos (no se sabe qué fuente acierta en ellos). Por eso la prueba de concordancia usa mediana ≤ 2 y al menos el 80 % de 30 muestras a ≤ 5 puntos, no media, máximo ni percentil 90 (con 20 muestras, dos atípicos bastaban para fallar). Un PDH no válido se registra con `debug!`; solo se avisa con `warn!` si no hay total de ninguna fuente. `cpu_probe [muestras] [intervalo_ms]` resume las fuentes.
- **Implementado en la 2.4:** la memoria sale de `GetPerformanceInfo` (total, disponible, commit y límite) y `EnumPageFilesW` (archivo de paginación, `Option`: `null` si falla), en `collect/psapi.rs` (`unsafe`) y `collect/memory.rs`. **No** usar el *swap* de sysinfo: en Windows es `CommitTotal − PhysicalTotal`, no el archivo de paginación (daba 1,54 GB frente a 0,11 GB reales). `used = total − disponible` incluye la lista modificada, que el «En uso» del Administrador de tareas no cuenta (~70 MB aquí). Validación automática: `scripts/memory-compare.ps1` (PDH + WMI, con tolerancias).
- **Implementado en la 2.5:** discos sobre `sysinfo` `Disks` (feature `disk`): volúmenes fijos o extraíbles con punto de montaje (sin red ni particiones sin letra), `id` = punto de montaje sin barra final (`C:`). E/S **por volumen** con los bytes acumulados de `IOCTL_DISK_PERFORMANCE` (sin admin; coincide con PDH `LogicalDisk` a < 1 %) → `rate_per_sec`, guardando la lectura anterior por `id` (un volumen nuevo empieza sin tasas). sysinfo deja la capacidad a 0 si falla: se convierte en `null`. Validación automática: `scripts/disk-compare.ps1` (escribe y borra 1 GB en `%TEMP%`) y `tests/disk.rs` (64 MB con `sync_all`). Pendrive USB real probado el 2026-12-14 con `examples/disk_watch.rs`: aparece y desaparece sin fallos.
- **Implementado en la 2.6:** red con `GetIfTable2` en `collect/iphlp.rs` (`unsafe`, tabla liberada en `Drop`) y `collect/network.rs`. Filtro: `HardwareInterface` && no filtro NDIS && no loopback && `OperStatus = Up` (sin listas de nombres; tres miniport WAN están `Up`, así que el estado no basta). `id` = GUID en minúsculas (sobrevive a renombrar); `adapter` = descripción. **No** usar sysinfo `network` (filtro heurístico, alias como clave). Validación automática: `scripts/network-compare.ps1` (pings de 65 000 bytes al router en 8 procesos, sin salir de la LAN) y `tests/network.rs` (UDP a `192.0.2.1`, RFC 5737). El Administrador de tareas muestra la red en bits/s.
- **Implementado en la 2.7:** procesos con `NtQuerySystemInformation(SystemProcessInformation)` en `collect/ntproc.rs` (`unsafe`; búfer reutilizado, límites comprobados, `read_unaligned`) y `collect/process.rs`. Una llamada lee todos (~3 ms) sin abrirlos. **No** usar sysinfo para procesos: sin elevación dejaba 173 de 310 a 0 (servicios). CPU = tiempo de CPU ÷ `GetActiveProcessorCount` (lectura anterior por PID + hora de creación); memoria = **conjunto de trabajo privado** (columna «Memoria» del Administrador de tareas). La hora de creación, los tiempos y el privado están en `Reserved1` (disposición estable desde Vista): las pruebas de `ntproc` la verifican contra `GetProcessTimes`/`GetProcessMemoryInfo`. Sin PID 0. Detalle bajo demanda `process_detail(pid)`: ruta y usuario con `PROCESS_QUERY_LIMITED_INFORMATION` (sin permisos: `null` + `partial`), padre solo si vive y es más antiguo. Validación automática: `scripts/process-compare.ps1` y `tests/process.rs`.

- CPU % de procesos normalizado dividiendo entre núcleos lógicos (como el Administrador de tareas).
- Filtrar interfaces de red virtuales (Hyper-V, VPN, loopback).
- **Sin drivers de kernel** (WinRing0, PawnIO). Temperatura de CPU fuera de alcance: mostrar "No disponible sin driver" de forma explícita. Aprobado (D2, [ADR 0002](docs/adr/0002-sin-temperatura-cpu.md)). No usar WMI `MSAcpi_ThermalZoneTemperature` como "temperatura de CPU": no lo es y requiere admin. Leer de LibreHardwareMonitor/HWiNFO queda como posible mejora después de la v1. La frecuencia efectiva solo puede presentarse como *indicio* de throttling, nunca como medida térmica.
- Nunca pedir elevación automáticamente; los procesos con acceso denegado muestran campos parciales con indicador, sin pánico.

### Seguridad del frontend

- CSP restrictiva en `src-tauri/tauri.conf.json` (`script-src 'self'`, sin `unsafe-eval`; `style-src` admite `'unsafe-inline'` porque Angular inyecta los estilos de los componentes). No relajarla sin consultar. Angular trae activado el *critical CSS inlining*, que mete en `index.html` un `<style>` y un `<script>` en línea; Tauri les añade nonce y hash, y con un nonce en `style-src` el navegador **ignora `'unsafe-inline'`** y bloquea los estilos de los componentes. Por eso `angular.json` lo desactiva (`optimization.styles.inlineCritical: false`, tarea 3.1) y `scripts/check-csp.mjs` falla si `style-src` lleva nonce o hash.
- La CSP solo se aplica con el frontend embebido (`npm run tauri build`), no en `tauri dev`: se valida contra el build embebido. Ojo: el código evaluado por DevTools/CDP está exento de la CSP, así que no sirve para probarla; hay que inyectar un `<script>` en el documento.
- Capabilities mínimas (`core:default`); cada permiso nuevo se justifica.

### Concurrencia

- **Sampler** en hilo de SO dedicado (`std::thread`), único dueño de los recolectores: **nada de `Mutex` alrededor de `System`**. Publica en `tokio::sync::broadcast`. **Implementado en la 2.8** (`systempulse_core::engine`): `Sampler::spawn(config, factory)` crea la fuente **dentro** del hilo (PDH no es `Send`) y devuelve su error; espera con `recv_timeout` sobre el canal de parada (soltar el emisor lo despierta: apagado inmediato); salta plazos perdidos (`SamplerStats::skipped`); ring buffer con `Mutex` solo sobre el ring; `SystemSource` = CPU + memoria + discos + red (sin procesos hasta la 2.9). `tokio` solo con `sync`. Las pruebas de temporización no exigen retraso 0: en Windows un temporizador despierta hasta ~15,6 ms tarde; se comprueba que **no crezca**.
- **Suscripciones por tema (implementado en la 2.9):** `Sampler::subscribe_topic(Topic::Processes)` devuelve una `TopicSubscription` (guarda RAII: `Drop` resta el contador atómico del tema). Cada ciclo pasa los temas activos en `SampleContext.topics`; `SystemSource` crea el `ProcessCollector` al primer ciclo con suscriptores (ese snapshot sale sin procesos: un ciclo después ya hay % de CPU de un intervalo completo) y lo **suelta** al quedarse sin ellos (si no, el primer % al volver promediaría todo el hueco). `SamplerStats::process_samples` cuenta los snapshots con procesos. El ring buffer guarda copias **sin** procesos (ADR 0006). CPU, memoria, discos y red se recolectan siempre; el detalle por núcleo no es tema aparte: sale de la misma consulta PDH que el total (~0,3 ms).
- **Puente UI (implementado en la 3.11, `engine::stream`):** un solo hilo de SO (`systempulse-streams`) lee el broadcast con `blocking_recv` y reparte cada snapshot entre los streams abiertos (`StreamHub`); cada uno escribe en un `SnapshotSink` (en `src-tauri`, `ChannelSink` sobre `Channel<Snapshot>`). Se eligió un hilo en vez de una tarea tokio por suscripción para no añadir features de tokio (`rt`, `macros`) y hacer la copia sin procesos una sola vez por ciclo. Los streams que no pidieron procesos reciben esa copia; los que sí guardan una `TopicSubscription`. `Lagged` se ignora (solo importa el último snapshot). Sin throttling propio todavía: cada stream recibe todos los snapshots del sampler. **El emisor del broadcast no vive en `Shared`** (lo guardan el `Sampler` y su hilo): si no, una `TopicSubscription` viva lo mantendría y los receptores no verían nunca el cierre. Orden de apagado: `close_all` → `Sampler::shutdown` → `StreamHub::join`.
- **Ciclo de vida de los streams:** `tauri::ipc::Channel::send` sigue devolviendo `Ok` después de recargar la página, aunque nadie escuche (comprobado en la tarea 1.7). Por tanto, un error de envío **no** sirve para saber que el frontend se fue: cada stream necesita una cancelación explícita (generación, `CancellationToken` o `unsubscribe`). Desde la 3.11, `unsubscribe(id)` cierra un stream y `Builder::on_page_load` (`PageLoadEvent::Started`) cierra **todos** al recargar o navegar; el contador de generación del heartbeat de la 1.7 ya no existe.
- **Pausa con la ventana minimizada (3.8):** WebView2 **no** avisa a la página al minimizar ni al ocultar la ventana (`visibilitychange` no llega; comprobado en la 3.8), así que la pausa la decide el backend: `on_window_event` → `WindowEvent::Resized` + `is_minimized()` → `StreamHub::set_paused`. En pausa no se envía nada, los streams siguen abiertos con su id y se sueltan las suscripciones a procesos (se piden otra vez al reanudar; el primer snapshot después llega sin procesos). El sampler sigue muestreando. `StreamHub::sent` cuenta los mensajes enviados y el log lo escribe al pausar y al reanudar: si coincide, no hubo tráfico. Al volver, `TelemetryStore` ve el salto de tiempo (más de `GAP_FACTOR` × la separación anterior y al menos `MIN_GAP_MS`) y rellena con `get_recent`. Ocultar la ventana con `ShowWindow(SW_HIDE)` no produce ningún evento: el modo bandeja (v0.3) deberá llamar a `set_paused` él mismo.
- **Historial (implementado en la 4.2, `systempulse_core::store`, ADR 0008):** `Store::spawn(&sampler, StoreConfig)` crea el hilo `systempulse-store`, que lee el `broadcast` (sin `mpsc`), agrupa en ventanas de 5 s (`window.rs`, lógica pura) y escribe un lote cada 30 s en una transacción (`writer.rs`). Si recibe `Lagged`, recupera del *ring buffer* con `Sampler::recent_handle()` sin duplicar por `ts_ms`. Un fallo deja las ventanas en memoria (máximo 1 h) y se reintenta en el siguiente lote; lo perdido se cuenta en `StoreStatus`: nunca en silencio. Una sola instancia escribe (`File::try_lock` sobre `systempulse.lock`) y la otra toma el relevo. Una base dañada se renombra a `.corrupt-<fecha>`, nunca se borra. El cierre del canal es la señal para vaciar el último lote; orden: `close_all` → `Sampler::shutdown` → `StreamHub::join` → `Store::join`. El estado llega a la vista Historial con `get_history_status` (4.6).
- **Ajustes del historial (4.7):** `Store::configure(StoreOptions { window, retention })` por un `watch`, que se mira con cada muestra. Reducir la retención borra al momento; la confirmación la pide **solo la vista**. Alargar la ventana espera al próximo límite de la nueva, para no repetir una hora ya guardada. El gráfico de 1 h usa el paso más largo de los guardados. Con `settings.json` dañado la retención es la **máxima**, nunca la de por defecto (borraría datos).
- **Agregados (4.3, `store/rollup.rs`):** tras cada lote, en transacciones aparte y con un límite de 200 ms. Un minuto se cierra cuando ya hay una ventana posterior; la hora sale del minuto. Media ponderada por `n`, p95 de las medias por minuto (solo en la hora), `NULL` no cuenta. `rollup_state` avanza en la misma transacción; las ventanas que llegan tarde rehacen su minuto y su hora, y un agregado nunca se sustituye por otro con menos muestras. Reglas por columna en `docs/DATABASE.md`.
- **Retención (4.4, `store/retention.rs`):** al arrancar y cada hora, solo con los agregados al día; por tramos y con un límite de 200 ms por lote. Nunca pasa del `until_ts` del nivel siguiente. La hora de referencia no es el reloj a secas (`trusted_now`): tras un hueco de más de un día se usa la hora anterior al hueco hasta tener un día de datos nuevos, para que un reloj adelantado no borre el historial.
- **Lectores de historial (4.5, `store/query.rs`):** `history(path, query, window, now)` en `spawn_blocking`, con conexión propia de solo lectura por consulta (WAL) y una transacción para que todas las series vean el mismo instante. 7 y 30 días leen antes el archivo de corrido (`read_ahead`): en frío, 30 días pasó de ~190 a ~65 ms. Si falta la base o su esquema, todo son huecos, sin error.
- Usar `tauri::async_runtime`; no crear otro runtime de tokio.
- Temporización por deadline (`t0 + N·intervalo`), nunca `sleep(intervalo)`.
- Intervalo mínimo de muestreo: 500 ms.
- Configuración en caliente con `tokio::sync::watch`. El apagado ordenado se propaga cerrando canales, sin `CancellationToken`.
- **Intervalo en caliente (implementado en la 3.12):** `Sampler::set_interval` envía el valor por un `watch` (`send_if_modified`: repetirlo no hace nada); el hilo lo mira al **principio de cada ciclo**, así que el plazo ya programado se respeta y los siguientes se cuentan desde él (`t0 += intervalo·n`, `n = 0`). Pasar de 5 s a 0,5 s tarda hasta 5 s en notarse: el hilo no se despierta. Cero hace `panic` (lo impide `config`). `update_settings` valida, guarda y después aplica, bajo el `Mutex` de `SettingsState` (las actualizaciones no se cruzan); si guardar falla no cambia nada.
- **Ajustes (3.12, `systempulse_core::config`):** `Settings { sampleIntervalMs, theme, byteUnits, networkUnits }` y, desde la 4.7, `storeIntervalMs`, `rawRetentionHours`, `minuteRetentionDays` y `hourRetentionDays` (listas cerradas en `config.rs`, repetidas en la vista), en `settings.json` (`camelCase`, `#[serde(default)]`: los campos que faltan toman su valor por defecto y los desconocidos se ignoran). Leer nunca falla: archivo ausente → valores por defecto; corrupto (o con un valor de enum desconocido) → valores por defecto + `warn!`, sin tocar el archivo; intervalo fuera de 500–5000 ms → se ajusta + `warn!`. Guardar valida (`ConfigError::InvalidInterval`) y escribe de forma atómica: `settings.json.tmp` + `sync_all` + `rename` (en Windows sustituye el destino). El tema y las unidades ya están en el modelo para que la 3.9 sea solo interfaz.

### Almacenamiento

- Ruta: `%LOCALAPPDATA%\SystemPulse\systempulse.db`. Logs en `%LOCALAPPDATA%\SystemPulse\logs` (un archivo por día UTC, 14 días; filtro con la variable `SYSTEMPULSE_LOG`). Ajustes en `%LOCALAPPDATA%\SystemPulse\settings.json` (3.12). Todas las rutas salen de `systempulse_core::paths`; `SYSTEMPULSE_DATA_DIR` sustituye la carpeta completa y es **obligatoria en las pruebas con la app real que escriban historial**, para no tocar el del usuario. Nada sale del equipo.
- `journal_mode=WAL`, `synchronous=NORMAL`, `temp_store=MEMORY`, `foreign_keys=ON`; `WITHOUT ROWID` con PK compuesta.
- Downsampling por niveles: crudo (48 h) → 1 min (30 d) → 1 h (365 d). Retención por rangos de `ts`; Vacuum incremental cada hora, solo si sobra más de 1 MB. Todo dentro del hilo escritor.
- Timestamps `INTEGER` en ms Unix UTC; la zona horaria solo en la UI.
- Nivel crudo: media **y máximo** de cada ventana de 5 s. Sin historial de procesos ni de cada núcleo en el MVP (D14, ADR 0008).
- Migraciones con un migrador propio sobre `user_version`, una transacción por versión, aplicadas al arrancar (D15: `rusqlite_migration` 2.9 exige `rusqlite` 0.43).
- `get_history` elige nivel por rango (1 h crudo, 24 h y 7 d minuto, 30 d hora), agrupa en Rust y limita a 2.000 puntos por serie. La rejilla solo incluye intervalos terminados. Un hueco falso por el muestreo de 5 s (ventana vacía junto a una con dos muestras) se rellena; los demás son `null`. Las estadísticas de 30 días salen de los minutos, o de las horas si los minutos no cubren lo mismo (`statsLevel`).
- **Esquema (4.1, `systempulse_core::store`):** `store::open(path)` configura y migra; SQL en `store/migrations/000N_*.sql`. **Una migración publicada no se edita nunca:** se añade otra. `auto_vacuum` va antes que WAL (después no tiene efecto) y la versión se comprueba antes de escribir nada. Tablas `STRICT`; `NULL` = sin dato. Referencia: `docs/DATABASE.md`.

### Frontend

- Angular zoneless con signals; los gráficos llaman a `setOption` fuera de la detección de cambios y con `animation: false`.
- Componente envoltorio propio para ECharts (no `ngx-echarts`); sparklines y gauge en SVG propio, sin ECharts (D7, ADR 0007).
- Barra de título **nativa** en el MVP, con el tema sincronizado (D8). Interfaz en **español**, con los textos agrupados por vista; sin i18n en el MVP (D9). Unidades por defecto como el Administrador de tareas: memoria y disco en binarias rotuladas «GB», red en bits/s (D13).
- `null` se muestra como «—» con el motivo; en los gráficos, `connectNulls: false` (un hueco nunca es un 0). Las series viven en buffers circulares, no en arrays dentro de signals (PHASE3 §4).
- Ningún componente importa `@tauri-apps/api`: solo la carpeta `src/app/core/tauri/` (`TelemetryService` y `setWindowTheme`, acordado en la 3.1). En las pruebas, `mockIPC` de `@tauri-apps/api/mocks`; `isTauri()` necesita además `globalThis.isTauri = true`.
- **Sistema de diseño (3.1):** tokens `--sp-*` en `src/styles/_tokens.scss` (mixins `light-theme` y `dark-theme`); los componentes nunca escriben colores literales. `ThemeService` pone `data-theme` en `<html>` (sistema, claro u oscuro) y sincroniza la barra nativa con el comando propio `set_window_theme` (sin permisos nuevos). Contraste AA comprobado por `npm run check:contrast` (también en el CI): al cambiar un color, ejecutarlo. Página de muestra en `/dev/styleguide`, solo en desarrollo; los componentes de la 3.4 se añaden ahí.
- `@angular/cdk` para virtual scroll y overlays; **sin Angular Material** (aspecto propio de app de escritorio).
- Pausar las actualizaciones a la UI cuando la ventana está minimizada (hecho en la 3.8, en el backend: ver Concurrencia).
- Al abrir una vista, precargar desde el ring buffer para que los gráficos no arranquen vacíos.
- Las 11 secciones del brief en la navegación (`src/app/layout/sections.ts`, tarea 3.2). Las que no están en el MVP (GPU, Diagnóstico, Alertas) se ven atenuadas con «Próximamente» y abren una página común que dice cuándo llegan (acordado en la 3.2). Atajos `Ctrl+1…8` para las 8 del MVP (Historial es el 8). La barra lateral se pliega a iconos con su botón y sola por debajo de 1100 px.
- **Iconos:** Fluent UI System Icons (Microsoft, MIT), variante *Regular 20*: solo el trazado `d` copiado en `src/app/shared/icons/icons.ts` y mostrado con `<sp-icon>`; licencia en `THIRD-PARTY-NOTICES.md`. Sin paquete npm ni fuentes de iconos. Para añadir uno, copiar su `d` del repositorio de Microsoft.
- **Telemetría en el frontend (3.3):** `TelemetryService` (`core/tauri/`) solo hace IPC; el estado vive en `core/stores/`. `TelemetryStore` tiene **la única suscripción del sistema**, que abre el shell: se suscribe *antes* de pedir `get_recent` y quita los duplicados por `tsMs`; en vivo no descarta por fecha, porque el reloj de pared puede retroceder. `ProcessStore` no es global: va en `providers` de la vista Procesos y abre y cierra su stream con ella. Las series (`core/series/`, 300 muestras, huecos como `null`) no son signals: quien las dibuje debe leer `revision`.

- **Componentes compartidos (3.4):** en `shared/components/` (`sp-metric-card`, `sp-sparkline`, `sp-gauge`, `sp-core-grid`, `sp-unavailable`) y formatos en `shared/pipes/`. Toda métrica en pantalla pasa por `format.ts`: las funciones devuelven `null` sin dato y los pipes, «—». `formatBits` recibe **bytes/s** y `formatFrequency`, MHz (las unidades del backend). `sp-core-grid` recibe el número de procesadores aparte, porque `perCorePct` puede llegar vacío, y solo rotula P/E si hay bases distintas.
- **Gráficos y tabla (3.4):** `echarts` solo se importa en `shared/components/echarts.ts` (token `CHART_INIT`, que las pruebas sustituyen porque jsdom no tiene canvas) y `sp-chart` recibe arrays ya leídos de las series. Su eje Y sale de un `ChartScale` (`PERCENT_SCALE`, `rateScale()`, `BITS_SCALE`; los dos últimos reciben **bytes/s**), que redondea en la unidad mostrada. No usar un `formatter` de tooltip con HTML propio: los nombres de redes y volúmenes los pone el usuario. `sp-data-table` selecciona por `rowId`, no por posición; su alto de fila (`ROW_HEIGHT`, 32 px) debe coincidir con `--sp-row-height`.
- **Vista general (3.5):** no abre suscripciones, lee la del shell. Los totales de disco y red (`diskTotals`, `networkTotals` en `telemetry.store.ts`) suman solo los valores conocidos y son `null` si no hay ninguno. El shell expone `data-stream-id`, `data-received` y `data-samples` para los scripts de verificación. El consumo se mide con la ventana a la vista (`measure-consumption.ps1 -KeepOnTop`): el script rechaza las tandas en que quedó tapada.
- **Vistas de detalle (3.6):** comparten la disposición de `features/_view-page.scss` (cabecera, panel de cifras con `data-testid="fact-<id>"` y paneles con gráfico). El gráfico va de 60 s a 5 min con `sp-window-toggle`. Las muestras de CPU que salieron de `GetSystemTimes` se guardan en la serie `cpu.fallback` y `sp-chart` las marca con un círculo hueco (`ChartSeries.marked`); la vista dice cuántas hay. `measure-consumption.ps1 -View cpu` mide con esa vista abierta (la abre `scripts/open-view.mjs` por CDP). Almacenamiento y Red listan los dispositivos de cada snapshot (botones con `aria-pressed`, `data-testid="volume-<id>"` o `"interface-<guid>"`); el elegido es un `linkedSignal` que vuelve al primero si el suyo desaparece. `verify-stream.mjs` cierra el stream de la página para probar el cierre y después recarga: se puede ejecutar antes que los demás scripts.
- **Configuración (3.9):** `SettingsStore` (raíz, lo carga el shell) es el único dueño de los ajustes en el frontend: pone el tema en `ThemeService` y expone `units` y `format` (`metricFormat`: `bytes`, `rate`, `network`). Las vistas formatean con `settings.format()` **dentro** de sus `computed`, para que un cambio de unidades las repinte; las funciones exportadas (`describeVolume`, `describeInterface`, `processColumns`) reciben el formato y usan el de por defecto si no. La red se dibuja con `networkScale(units)`. Los minigráficos de la vista general cubren 60 s con cualquier intervalo (`60 000 / intervalMs` muestras). `update(cambio)` guarda en cola, sobre los ajustes vigentes; si falla, no cambia nada y la vista vuelve a marcar el valor guardado (Angular no reescribe `[checked]` si su valor no cambió).
- **Vista Historial (4.6, `features/history/`):** consulta al cambiar de rango o dispositivo y cada minuto; el aviso del minuto sale de `TelemetryStore.latest()`, así que minimizada no consulta. Descarta la respuesta de una consulta anterior. Los cuatro `sp-chart` llevan `historical` (fechas en el eje, `dataZoom` interior) y comparten `[(zoom)]`. ECharts anula **siempre** la rueda sobre un gráfico con `dataZoom`, aunque se pida solo con Ctrl: `letThePageScroll` corta el evento antes de que le llegue.
- **Vista Procesos (3.7):** su `ProcessStore` (en `providers`) abre el único stream con procesos y lo cierra al salir; el host expone `data-stream-id` y `data-count` para los scripts. Usa `sp-data-table` (orden por CPU de mayor a menor al entrar) y filtra por nombre o por el principio del PID (`matchesQuery`). El detalle es un `resource()` que llama a `get_process_detail` una vez por cada proceso elegido; CPU y memoria del panel salen de la lista en vivo. «Parcial» cuando Windows niega ruta o usuario; «El proceso terminó» si deja de estar en la lista. Enviar ~300 procesos por segundo no satura la UI (R7, medido en la 3.7): no hacen falta diferencias.

### Dependencias

Cada dependencia entra solo en la fase en que se necesita y con justificación (PHASE0 §3). Las opcionales (`nvml-wrapper`, Playwright) requieren aprobación explícita; `nvml-wrapper` además requiere hardware NVIDIA para probarlo (ver Entorno de desarrollo). Errores tipados con `thiserror` en `systempulse-core` (sin `Box<dyn Error>` en la API pública); logs con `tracing`.

## Pruebas y calidad

- **Datos simulados solo en pruebas:** implementaciones falsas de `Collector` viven en `#[cfg(test)]` o fixtures, nunca en código de producción.
- Pruebas de integración del núcleo con recolección real y SQLite en memoria (`crates/systempulse-core/tests/`); benchmarks con `criterion` (sin features por defecto) en `crates/systempulse-core/benches/`: `cargo bench -p systempulse-core --bench cycle`. El CI no los ejecuta (en un runner compartido el tiempo es ruido); clippy sí los compila.
- Frontend: Vitest, `angular-eslint`, Prettier.
- Antes de dar una tarea por terminada deben pasar todos estos comandos (los mismos que correrá el CI):

  ```powershell
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  $env:RUSTDOCFLAGS='-D warnings'; cargo doc --workspace --no-deps
  cargo test --workspace
  cargo deny check
  npm run lint
  npm run format:check
  npm run check:contrast
  npm test
  npm run build
  ```

- **CI** (`.github/workflows/ci.yml`): se ejecuta en cada PR y en cada push a `main`, con tres jobs en paralelo: `frontend` (Windows), `rust` (Windows, con caché de `target/`; además genera la documentación con `cargo doc` sin avisos y comprueba que los tipos TS generados estén al día) y `cargo-deny` (Linux, porque la action usa Docker). Las actions van fijadas por **SHA de commit** con la versión en un comentario; al actualizarlas, obtener el SHA nuevo de la release (`gh api repos/<owner>/<repo>/commits/<tag> --jq .sha`). Permisos mínimos (`contents: read`). El build de Rust no necesita `dist/` (en dev Tauri no incrusta el frontend), por eso los jobs no dependen entre sí.
- **Flujo de trabajo:** los cambios entran en `main` mediante PR con el CI en verde. No hacer push directo a `main` salvo que el usuario lo pida.
- **Lints de Rust** en `[workspace.lints]` (cada crate los hereda con `[lints] workspace = true`): `unsafe_code = "deny"`. Donde haga falta `unsafe` (PDH/DXGI), se permite solo en ese módulo con `#[allow(unsafe_code)]` y cada bloque lleva un comentario `// SAFETY:` (lo exige `clippy::undocumented_unsafe_blocks`). Tampoco se permiten `dbg!`, `todo!`, `unimplemented!`, `println!` ni `eprintln!` (los mensajes van por `tracing`).
- **cargo-deny** (`deny.toml`, solo el árbol `x86_64-pc-windows-msvc`): las licencias son una lista blanca de las que aparecen hoy (MIT, Apache-2.0, BSD-3-Clause, Zlib, Unicode-3.0). MPL-2.0 solo se permite por crate (5 crates transitivos de Tauri). Una licencia nueva hace fallar el check y se revisa con el usuario antes de añadirla. Los crates duplicados solo dan aviso.
- **npm 11** bloquea los scripts de instalación de paquetes no aprobados (`allowScripts`). Los 4 bloqueados hoy (esbuild, lmdb, msgpackr-extract, @parcel/watcher) no hacen falta; no aprobar scripts sin justificarlo. Por esa misma restricción, `ng add` falla: instalar el paquete con `npm install -D` y ejecutar su schematic con `ng generate <paquete>:ng-add`.
- Arreglar vulnerabilidades de `npm audit` subiendo versiones a mano; nunca usar `npm audit fix --force`.
- `npm test` se ejecuta una vez (`--watch=false`); `npm run test:watch` para desarrollo. Prettier no formatea Markdown ni `src-tauri/` (ver `.prettierignore`).
- Validar métricas contra el Administrador de tareas y Resource Monitor; documentar cada métrica en `docs/REQUIREMENTS.md`.
- **Verificar en la ventana real** cualquier cambio que toque IPC, CSP o ciclo de vida, no solo con pruebas unitarias. Hay que arrancar la app con `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<puerto>` y usar `scripts/verify-stream.mjs`, `scripts/check-csp.mjs`, `scripts/verify-shell.mjs` (navegación, atajos con teclado real y ventana mínima), `scripts/verify-overview.mjs` (valores del DOM frente al backend), `scripts/verify-cpu-memory.mjs` (vistas CPU y Memoria frente al backend y frente a PDH y WMI), `scripts/verify-storage-network.mjs` (Almacenamiento y Red frente a WMI, PDH y `Get-NetAdapter`), `scripts/verify-removable.mjs` (pendrive que aparece y desaparece sin recargar; necesita a una persona), `scripts/verify-processes.mjs` (Procesos con ≥ 500 procesos: fps del scroll, latencia de búsqueda y orden, detalle frente a Get-Process y PDH), `scripts/verify-pause.mjs` (minimiza 30 s: 0 mensajes según el log, series sin hueco al restaurar), `scripts/verify-store.mjs <exe> <puerto>` (arranca la app él mismo en una carpeta de datos temporal: filas y agregados de la base frente a un cálculo independiente, segunda instancia, relevo y cierre a la fuerza), `scripts/verify-history.mjs <exe> <puerto>` (arranca la app él mismo con datos sintéticos de 31 días: los cuatro rangos por IPC y en la vista frente a SQL aparte, huecos, zoom, ventana mínima, tiempos y memoria), `scripts/verify-storage-settings.mjs <exe> <puerto>` (arranca la app él mismo con datos temporales: tamaño, retención con confirmación e intervalo del historial en caliente), `scripts/verify-settings.mjs <exe> <puerto>` (arranca la app él mismo: intervalo en caliente, rechazo de valores fuera de rango, persistencia tras reiniciar y `settings.json` corrupto; en una carpeta temporal), `scripts/verify-settings-view.mjs <exe> <puerto>` (la vista Configuración pulsada como un usuario: tema, unidades e intervalo aplicados al momento en la vista general y tras reiniciar; en una carpeta temporal) y, para la página de muestra en `tauri dev`, `scripts/verify-styleguide.mjs` (procedimiento en [docs/TESTING.md](docs/TESTING.md)). Al terminar, cerrar por PID los procesos de la app que se hayan lanzado.

## Particularidades del entorno (Windows 11 + PowerShell 5.1)

Problemas que ya ocurrieron y cómo evitarlos:

- **Mensajes de commit multilínea:** pasar un here-string a `git commit -F -` falla en PowerShell 5.1, porque el texto llega como argumento y Git lo interpreta como una ruta. Escribir el mensaje en un archivo del scratchpad y usar `git commit -F <archivo>`. Lo mismo con el cuerpo de los PR: `gh pr create --body-file <archivo>`.
- **`$ErrorActionPreference = 'Stop'` con programas nativos:** cualquier línea en stderr (rustup, git, cargo escriben progreso ahí) se convierte en excepción. Usar `'Continue'` y juzgar por `$LASTEXITCODE`. Por eso PowerShell marca a veces como «fallidos» comandos de git que terminaron con código 0.
- **`gh ... --jq` con comillas o `\(...)`** se rompe al pasar por PowerShell. Usar `--json` + `ConvertFrom-Json`.
- **Canalizar texto de PowerShell a `node`** añade un BOM y rompe `JSON.parse`. Mejor escribir a un archivo o procesarlo en PowerShell.
- **`Get-Content` muestra mal los acentos de archivos UTF-8 sin BOM** (`Â§`), aunque el archivo esté bien. Los `.ps1` del repo usan solo ASCII para que Windows PowerShell 5.1 los lea bien.
- **PATH:** tras instalar herramientas, una terminal ya abierta no ve el PATH nuevo. En una sesión nueva no pasa.
- **Ejecutar scripts:** `powershell -ExecutionPolicy Bypass -File docs\setup-check.ps1` (solo afecta a esa ejecución).
- **Finales de línea:** `.gitattributes` fuerza LF en el repo y CRLF solo en `.ps1`/`.bat`/`.cmd`. Los avisos «CRLF will be replaced by LF» son normales.
- **Primera compilación de Tauri:** ~3 min en local (y más en el CI sin caché); las siguientes, segundos.
- **`npm run tauri dev`** termina con código 255 al cerrar la ventana: es lo normal.

## Problemas conocidos y limitaciones

| Tema | Situación | Mitigación |
| --- | --- | --- |
| Temperatura de CPU | No disponible sin driver de kernel | ADR 0002: mostrar «No disponible sin driver» |
| `Channel::send` tras recargar la página | Sigue devolviendo `Ok` sin receptor | Cancelación explícita en cada stream (ver Concurrencia) |
| CSP en `tauri dev` | No se aplica | Verificarla con el build embebido (`scripts/check-csp.mjs`) |
| npm 11 `allowScripts` | Bloquea los scripts de instalación de 4 paquetes y hace fallar `ng add` | No hacen falta; `npm install -D` + `ng generate <pkg>:ng-add` |
| Licencia en GitHub | El detector no reconoce la licencia dual (dos archivos) | Válida igualmente; el README lo explica |
| Crates duplicados (windows-sys, syn…) | Vienen del árbol de Tauri | `cargo deny` solo avisa |
| Uso de CPU con batería | PDH `% Processor Time` a veces no es válido (`PDH_CALC_NEGATIVE_DENOMINATOR`): el total en el 4–8 % de las lecturas en el hallazgo inicial y en 1 de 600 en la 3.10; algún núcleo, en el 8 % de las muestras a 1 s. Enchufado, 0 de 300 (2026-12-14) | El total tiene respaldo con `GetSystemTimes` (tarea 3.10): 0 `null` en 600 lecturas con batería. El uso por núcleo sigue con huecos (a veces la lista entera llega vacía): la UI debe dibujarlos como huecos. Las pruebas toleran huecos aislados |
| Protección de rama | `main` no exige checks: GitHub permite fusionar con el CI en curso | Fusionar solo con el CI en verde; valorar activarla |
| CI del PR #1 ejecutado dos veces | Dos eventos `pull_request` sobre el mismo commit; no es un problema de configuración | Vigilar si se repite |
| GPU (v0.3) | Este equipo solo tiene Intel Iris Xe: no se puede probar NVML | `nvml-wrapper` fuera hasta tener hardware NVIDIA |
| VM limpia (Fase 7) | Windows 11 Home no tiene Hyper-V ni Sandbox | VirtualBox o VMware |

## Objetivos de consumo (D5, aprobada el 2026-12-13, [ADR 0005](docs/adr/0005-objetivos-de-consumo.md))

- Backend: < 1 % CPU promedio a 1 Hz y < 40 MB RSS.
- App completa con UI visible en Overview a 1 Hz: < 3 % CPU.
- Se **exigen** en las tareas 3.5 y 4.8. La línea base de la 1.10 solo se registra. **Cumplidos en la 3.5** (2026-12-15): app 0,15 % de CPU, backend 0,04 % y 36,9 MB, WebView2 163,7 MB. El working set del backend es el margen más justo: una tanda suelta llegó a 40,7 MB. Con el historial (4.5) son 38,1 MB en la vista general y **39,9 tras consultarlo**; con la vista Historial abierta, **39,3 con el método del ADR 0005** (4.7, cumple), aunque tras un uso intenso llega a 40,1–40,5, estable y sin crecer. Se exige en la 4.8.
- **Estabilidad (2026-12-18, antes de la Fase 4):** `scripts/measure-stability.ps1` midió 3 h con la vista Procesos: memoria, handles e hilos planos (backend 35,2 MB de working set y 17,0 MB privada tras una hora de calentamiento). Es la línea base para la prueba de 8 h de la 4.8. La memoria que añade SQLite (medida fuera del repo) está en `docs/DATABASE.md`.
- WebView2: < 250 MB de **memoria privada** con la UI completa (fijado el 2026-12-13 con la línea base de 142,6 MB). Se mide la privada y no el working set porque este incluye DLL de Edge compartidas y varía con el resto del sistema.
- Método (ADR 0005): build de **release**; CPU normalizada entre los procesadores lógicos, como el Administrador de tareas; RAM = working set (y private bytes); backend = `systempulse.exe`, ventana = sus `msedgewebview2.exe` descendientes; mediana de varias tandas con `scripts/measure-consumption.ps1`. Portátil enchufado y mismo plan/modo de energía, anotados en `docs/TESTING.md`.

## Alcance del MVP (v0.1)

Aprobado tal cual (D3, [ADR 0003](docs/adr/0003-alcance-mvp.md)). No añadir funcionalidades de versiones posteriores al MVP sin consultar.

Fases 1–4: Overview, CPU, Memoria, Almacenamiento, Red, Procesos, Historial básico y Settings mínimos, con CI y la documentación completa. Después: v0.2 alertas + exportación; v0.3 GPU + modo bandeja; v0.4 anomalías + diagnósticos; v1.0 optimización e instalador. Roadmap y criterios de aceptación por tarea en PHASE0 §11–12.

## Licencia y repositorio (D10)

Aprobado el 2026-12-12 ([ADR 0004](docs/adr/0004-licencia-y-repo-publico.md)):

- Licencia dual **MIT OR Apache-2.0**: archivos `LICENSE-MIT` y `LICENSE-APACHE`, y `license = "MIT OR Apache-2.0"` en todos los `Cargo.toml` (y `"license"` equivalente en `package.json`).
- Repositorio en GitHub **público desde el primer commit**.
- El email de Git **del repo** es la dirección noreply de GitHub (`160157349+Junix1717@users.noreply.github.com`), con nombre «Jose Araya». Nunca commitear con el email personal del usuario.
- Titular del copyright en `LICENSE-MIT`: Jose Araya. `LICENSE-APACHE` es el texto canónico sin modificar.
- `.gitignore` excluye como mínimo `target/`, `node_modules/`, `*.db`, `*.db-wal`, `*.db-shm` y `*.log`. Nunca commitear secretos, bases de datos ni logs.
- `cargo-deny` en CI verifica que cada dependencia tenga una licencia compatible.

## Documentación a mantener

`README.md`, `CLAUDE.md`, `CHANGELOG.md`, `docs/REQUIREMENTS.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/DATABASE.md`, `docs/TESTING.md`, `docs/adr/`.

Todos existen desde la tarea 1.9. `docs/DATABASE.md` describe el esquema real desde la tarea 4.1: se actualiza con cada migración. `docs/REQUIREMENTS.md` define cada métrica como **propuesta**: cada tarea de recolector (2.3–2.7) la confirma con su fuente real y el resultado de la comparación con el Administrador de tareas. `CHANGELOG.md` sigue Keep a Changelog: cada PR con cambios visibles añade una línea en «Sin publicar».

`docs/ARCHITECTURE.md` y `docs/TESTING.md` se actualizan cuando cambia lo implementado o se añaden pruebas.

`docs/ROADMAP.md` es el seguimiento de tareas: al completar una, marcarla ✅ con su commit o PR en el mismo cambio, y actualizar el «Estado actual» de este archivo. Los criterios de aceptación no se duplican ahí: viven en PHASE0 §12, para la Fase 3 en `docs/PHASE3.md` §11 y para la Fase 4 en `docs/PHASE4.md` §8.

## Decisiones pendientes

- **Resueltas:**
  - D1 — workspace con `systempulse-core` separado (aprobada el 2026-12-12, ADR 0001).
  - D2 — sin temperatura de CPU, con aviso visible (aprobada el 2026-12-12, ADR 0002).
  - D3 — alcance del MVP tal como lo define PHASE0 §11 (aprobada el 2026-12-12, ADR 0003).
  - D4 — hardware de desarrollo: único equipo, descrito en «Entorno de desarrollo» (confirmado el 2026-12-12).
  - D10 — licencia dual MIT OR Apache-2.0 y repo público desde el primer commit (aprobada el 2026-12-12, ADR 0004).
  - D5 — objetivos de consumo (aprobada el 2026-12-13, ADR 0005): se exigen en la 3.5 y la 4.8; la 1.10 solo registra la línea base.
  - D6 — frecuencias y retención (aprobada el 2026-12-13, [ADR 0006](docs/adr/0006-frecuencias-y-retencion.md)): muestreo y UI a 1 s (0,5–5 s); procesos a 1 s solo con suscriptores; *ring buffer* de 300 snapshots sin procesos; almacenamiento crudo cada 5 s (1–60 s) con la **media** de la ventana; retención 48 h / 30 d / 365 d; procesos top 10 + 10 cada 60 s, 7 días. Coste medido de un ciclo: ~8 ms, ~0,07 % de CPU.
  - D7, D8, D9 y D13 — decisiones de interfaz y respaldo de CPU con `GetSystemTimes` (aprobadas el 2026-12-14 con el plan de la Fase 3, [ADR 0007](docs/adr/0007-interfaz-fase-3.md)).
  - D14–D17 — persistencia: sin historial de procesos en el MVP, migrador propio, media y máximo en el nivel crudo, y el escritor lee el `broadcast` (aprobadas el 2026-12-24 con el plan de la Fase 4, [ADR 0008](docs/adr/0008-persistencia-fase-4.md)). Modifican en parte D6.
- **Pueden esperar a su fase:** D11 (v0.3) y D12 (Fase 7). Ver PHASE0 §13 y la tabla final de [docs/ROADMAP.md](docs/ROADMAP.md).

Actualizar este archivo cuando se resuelva cada decisión.
