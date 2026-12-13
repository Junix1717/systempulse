# CLAUDE.md — SystemPulse

Instrucciones permanentes para el agente de desarrollo. Fuentes de verdad: [docs/BRIEF.md](docs/BRIEF.md) (requisitos y metodología) y [docs/PHASE0.md](docs/PHASE0.md) (análisis técnico de la Fase 0). Si este archivo y esos documentos se contradicen, avisar al usuario antes de actuar.

## Proyecto

SystemPulse es una app de escritorio para monitorear, analizar y diagnosticar los recursos del equipo, como alternativa moderna al Administrador de tareas de Windows. Tiene dos objetivos: ser una herramienta real de uso personal y de portafolio, y servir para que el usuario aprenda Rust, programación de sistemas, concurrencia y arquitectura.

**Estado actual:** Fase 1 en curso (aprobada el 2026-12-12). Hechas: 1.1 (toolchain verificado con `docs/setup-check.ps1`), 1.2 (repositorio Git y GitHub), 1.3 (workspace + `systempulse-core`), 1.4 (Angular + Tauri: `npm run tauri dev` abre la ventana), 1.5 (herramientas de calidad), 1.6 (CI en GitHub Actions) y 1.7 (`ping` + heartbeat por `Channel`). Siguiente: 1.8. Cada tarea necesita pruebas en verde y un commit propuesto; la Fase 2 no empieza sin aprobación del usuario.

**Repositorio:** https://github.com/Junix1717/systempulse (público), rama `main`. Titular del copyright: Jose Araya. Identidad de Git configurada **solo en este repo** (`git config --local`) con el email noreply de GitHub; la configuración global del equipo tiene el email personal, así que nunca cambiar ni saltarse la identidad local.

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
- **PDH:** usar siempre `PdhAddEnglishCounterW`. Como el SO está en inglés, R9 no aparece por sí solo: hacer una prueba manual con Windows en es-MX antes de cerrar la Fase 2.
- **GPU (v0.3):** solo se puede validar PDH `GPU Engine`/`GPU Adapter Memory` y DXGI. Mostrar memoria dedicada **y** compartida. La temperatura de GPU no está disponible en este equipo. **`nvml-wrapper` queda fuera** mientras no haya hardware NVIDIA para probarlo (regla 6).
- **Almacenamiento:** un solo disco físico. Probar la aparición y desaparición de unidades con un pendrive USB.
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
| Backend | Rust (stable, toolchain MSVC; `rust-version` mínimo 1.92, el que exige Tauri 2.13) |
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

- `trait Collector { fn collect(&mut self, ctx: &SampleContext) -> Result<Self::Output, CollectError> }`. Cada recolector guarda su lectura anterior para calcular deltas y tasas.
- `Snapshot` inmutable por ciclo, compartido como `Arc<Snapshot>`: `{ ts_ms, cpu, memory, disks, networks, processes?, gpu? }`.
- **Push, no pull:** el backend envía por `Channel`; la UI no hace polling con `invoke`.
- **Suscripción por tema:** procesos y detalle por núcleo solo se recolectan si alguna vista está suscrita.
- Comandos IPC: `get_static_info`, `subscribe`/`unsubscribe`, `get_history(range, resolution, metrics)`, `get_process_detail(pid)`, `get_settings`/`update_settings`.
- **Tipos TS generados desde Rust con `ts-rs`** en `src/app/core/generated`; nunca escribirlos a mano. CI verifica que están actualizados.

### Fuentes de datos

- `sysinfo` como fuente principal (features mínimas; `multithread` desactivado). Versión fijada y aislada tras `Collector`.
- Crate `windows` para lo que sysinfo no cubre bien: PDH (frecuencia efectiva = `% Processor Performance` × base, disco físico, GPU), DXGI, `GetPerformanceInfo` (commit).
- Contadores PDH siempre con `PdhAddEnglishCounterW` (independiente del idioma del SO).
- CPU % de procesos normalizado dividiendo entre núcleos lógicos (como el Administrador de tareas).
- Filtrar interfaces de red virtuales (Hyper-V, VPN, loopback).
- **Sin drivers de kernel** (WinRing0, PawnIO). Temperatura de CPU fuera de alcance: mostrar "No disponible sin driver" de forma explícita. Aprobado (D2, [ADR 0002](docs/adr/0002-sin-temperatura-cpu.md)). No usar WMI `MSAcpi_ThermalZoneTemperature` como "temperatura de CPU": no lo es y requiere admin. Leer de LibreHardwareMonitor/HWiNFO queda como posible mejora después de la v1. La frecuencia efectiva solo puede presentarse como *indicio* de throttling, nunca como medida térmica.
- Nunca pedir elevación automáticamente; los procesos con acceso denegado muestran campos parciales con indicador, sin pánico.

### Seguridad del frontend

- CSP restrictiva en `src-tauri/tauri.conf.json` (`script-src 'self'`, sin `unsafe-eval`; `style-src` admite `'unsafe-inline'` porque Angular inyecta los estilos de los componentes). No relajarla sin consultar.
- La CSP solo se aplica con el frontend embebido (`npm run tauri build`), no en `tauri dev`: se valida contra el build embebido. Ojo: el código evaluado por DevTools/CDP está exento de la CSP, así que no sirve para probarla; hay que inyectar un `<script>` en el documento.
- Capabilities mínimas (`core:default`); cada permiso nuevo se justifica.

### Concurrencia

- **Sampler** en hilo de SO dedicado (`std::thread`), único dueño de los recolectores: **nada de `Mutex` alrededor de `System`**. Publica en `tokio::sync::broadcast`.
- **Puente UI:** tarea tokio por suscripción, con throttling propio. `Lagged` es aceptable (solo importa el último snapshot).
- **Ciclo de vida de los streams:** `tauri::ipc::Channel::send` sigue devolviendo `Ok` después de recargar la página, aunque nadie escuche (comprobado en la tarea 1.7). Por tanto, un error de envío **no** sirve para saber que el frontend se fue: cada stream necesita una cancelación explícita (generación, `CancellationToken` o `unsubscribe`). El heartbeat de la 1.7 usa un contador de generación en `State`; las suscripciones de la 2.9/3.3 deben resolverlo igual.
- **Escritor SQLite:** hilo dedicado, `mpsc` acotado, inserción por lotes cada 15–30 s en una transacción. La persistencia no puede perder datos en silencio.
- **Lectores de historial:** `spawn_blocking` con conexión propia de solo lectura (WAL).
- Usar `tauri::async_runtime`; no crear otro runtime de tokio.
- Temporización por deadline (`t0 + N·intervalo`), nunca `sleep(intervalo)`.
- Intervalo mínimo de muestreo: 500 ms.
- Configuración en caliente con `tokio::sync::watch`; apagado ordenado con `CancellationToken` (el escritor vacía el último lote).

### Almacenamiento

- Ruta: `%LOCALAPPDATA%\SystemPulse\systempulse.db`. Logs en `%LOCALAPPDATA%\SystemPulse\logs`. Nada sale del equipo.
- `journal_mode=WAL`, `synchronous=NORMAL`, `temp_store=MEMORY`, `foreign_keys=ON`; `WITHOUT ROWID` con PK compuesta.
- Downsampling por niveles: crudo (48 h) → 1 min (30 d) → 1 h (365 d). Retención por rangos de `ts`; `VACUUM` incremental semanal. Todo dentro del hilo escritor.
- Timestamps `INTEGER` en ms Unix UTC; la zona horaria solo en la UI.
- Procesos: solo top 10 CPU + top 10 RAM cada 60 s, retenidos 7 días.
- Migraciones versionadas con `rusqlite_migration` (`user_version`), aplicadas al arrancar.
- `get_history` elige nivel por rango (≤ 2 h crudo, ≤ 7 d minuto, resto hora) y limita a ~2.000 puntos por serie.
- Esquema borrador en PHASE0 §9; el definitivo vive en `docs/DATABASE.md`.

### Frontend

- Angular zoneless con signals; los gráficos llaman a `setOption` fuera de la detección de cambios y con `animation: false`.
- Componente envoltorio propio para ECharts (no `ngx-echarts`), pendiente de confirmar (D7).
- `@angular/cdk` para virtual scroll y overlays; **sin Angular Material** (aspecto propio de app de escritorio).
- Pausar las actualizaciones a la UI cuando la ventana está minimizada u oculta.
- Al abrir una vista, precargar desde el ring buffer para que los gráficos no arranquen vacíos.
- Las 11 secciones del brief en la navegación; las que no están en el MVP (GPU, Diagnostics, Alerts) aparecen desactivadas como "Próximamente".

### Dependencias

Cada dependencia entra solo en la fase en que se necesita y con justificación (PHASE0 §3). Las opcionales (`nvml-wrapper`, Playwright) requieren aprobación explícita; `nvml-wrapper` además requiere hardware NVIDIA para probarlo (ver Entorno de desarrollo). Errores tipados con `thiserror` en `systempulse-core` (sin `Box<dyn Error>` en la API pública); logs con `tracing`.

## Pruebas y calidad

- **Datos simulados solo en pruebas:** implementaciones falsas de `Collector` viven en `#[cfg(test)]` o fixtures, nunca en código de producción.
- Pruebas de integración del núcleo con recolección real y SQLite en memoria (`crates/systempulse-core/tests/`); benchmarks con `criterion`.
- Frontend: Vitest, `angular-eslint`, Prettier.
- Antes de dar una tarea por terminada deben pasar todos estos comandos (los mismos que correrá el CI):

  ```powershell
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo deny check
  npm run lint
  npm run format:check
  npm test
  npm run build
  ```

- **CI** (`.github/workflows/ci.yml`): se ejecuta en cada PR y en cada push a `main`, con tres jobs en paralelo: `frontend` (Windows), `rust` (Windows, con caché de `target/`) y `cargo-deny` (Linux, porque la action usa Docker). Las actions van fijadas por **SHA de commit** con la versión en un comentario; al actualizarlas, obtener el SHA nuevo de la release (`gh api repos/<owner>/<repo>/commits/<tag> --jq .sha`). Permisos mínimos (`contents: read`). El build de Rust no necesita `dist/` (en dev Tauri no incrusta el frontend), por eso los jobs no dependen entre sí.
- **Flujo de trabajo:** los cambios entran en `main` mediante PR con el CI en verde. No hacer push directo a `main` salvo que el usuario lo pida.
- **Lints de Rust** en `[workspace.lints]` (cada crate los hereda con `[lints] workspace = true`): `unsafe_code = "deny"`. Donde haga falta `unsafe` (PDH/DXGI), se permite solo en ese módulo con `#[allow(unsafe_code)]` y cada bloque lleva un comentario `// SAFETY:` (lo exige `clippy::undocumented_unsafe_blocks`). Tampoco se permiten `dbg!`, `todo!`, `unimplemented!`, `println!` ni `eprintln!` (los mensajes van por `tracing`).
- **cargo-deny** (`deny.toml`, solo el árbol `x86_64-pc-windows-msvc`): las licencias son una lista blanca de las que aparecen hoy (MIT, Apache-2.0, BSD-3-Clause, Zlib, Unicode-3.0). MPL-2.0 solo se permite por crate (5 crates transitivos de Tauri). Una licencia nueva hace fallar el check y se revisa con el usuario antes de añadirla. Los crates duplicados solo dan aviso.
- **npm 11** bloquea los scripts de instalación de paquetes no aprobados (`allowScripts`). Los 4 bloqueados hoy (esbuild, lmdb, msgpackr-extract, @parcel/watcher) no hacen falta; no aprobar scripts sin justificarlo. Por esa misma restricción, `ng add` falla: instalar el paquete con `npm install -D` y ejecutar su schematic con `ng generate <paquete>:ng-add`.
- Arreglar vulnerabilidades de `npm audit` subiendo versiones a mano; nunca usar `npm audit fix --force`.
- `npm test` se ejecuta una vez (`--watch=false`); `npm run test:watch` para desarrollo. Prettier no formatea Markdown ni `src-tauri/` (ver `.prettierignore`).
- Validar métricas contra el Administrador de tareas y Resource Monitor; documentar cada métrica en `docs/REQUIREMENTS.md`.

## Objetivos de consumo (propuestos, D5)

- Backend: < 1 % CPU promedio a 1 Hz y < 40 MB RSS.
- App completa con UI visible en Overview a 1 Hz: < 3 % CPU.
- Medir backend y WebView2 por separado desde la Fase 1 (tarea 1.10).

## Alcance del MVP (v0.1)

Aprobado tal cual (D3, [ADR 0003](docs/adr/0003-alcance-mvp.md)). No añadir funcionalidades de versiones posteriores al MVP sin consultar.

Fases 1–4: Overview, CPU, Memoria, Almacenamiento, Red, Procesos, Historial básico y Settings mínimos, con CI y la documentación completa. Después: v0.2 alertas + exportación; v0.3 GPU + modo bandeja; v0.4 anomalías + diagnósticos; v1.0 optimización e instalador. Roadmap y criterios de aceptación por tarea en PHASE0 §11–12.

## Licencia y repositorio (D10)

Aprobado el 2026-12-12 ([ADR 0004](docs/adr/0004-licencia-y-repo-publico.md)):

- Licencia dual **MIT OR Apache-2.0**: archivos `LICENSE-MIT` y `LICENSE-APACHE`, y `license = "MIT OR Apache-2.0"` en todos los `Cargo.toml` (y `"license"` equivalente en `package.json`).
- Repositorio en GitHub **público desde el primer commit**.
- Antes del primer commit, configurar el email de Git **del repo** con la dirección noreply de GitHub. Nunca commitear con el email personal del usuario.
- Preguntar al usuario qué nombre usar en el aviso de copyright al crear los archivos de licencia (tarea 1.2).
- `.gitignore` excluye como mínimo `target/`, `node_modules/`, `*.db`, `*.db-wal`, `*.db-shm` y `*.log`. Nunca commitear secretos, bases de datos ni logs.
- `cargo-deny` en CI verifica que cada dependencia tenga una licencia compatible.

## Documentación a mantener

`README.md`, `CLAUDE.md`, `CHANGELOG.md`, `docs/REQUIREMENTS.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/DATABASE.md`, `docs/TESTING.md`, `docs/adr/`.

`docs/ROADMAP.md` es el seguimiento de tareas: al completar una, marcarla ✅ con su commit o PR en el mismo cambio, y actualizar el «Estado actual» de este archivo. Los criterios de aceptación no se duplican ahí: viven en PHASE0 §12.

## Decisiones pendientes

- **Resueltas:**
  - D1 — workspace con `systempulse-core` separado (aprobada el 2026-12-12, ADR 0001).
  - D2 — sin temperatura de CPU, con aviso visible (aprobada el 2026-12-12, ADR 0002).
  - D3 — alcance del MVP tal como lo define PHASE0 §11 (aprobada el 2026-12-12, ADR 0003).
  - D4 — hardware de desarrollo: único equipo, descrito en «Entorno de desarrollo» (confirmado el 2026-12-12).
  - D10 — licencia dual MIT OR Apache-2.0 y repo público desde el primer commit (aprobada el 2026-12-12, ADR 0004).
- **Pueden esperar a su fase:** D5–D9 y D11–D13 (ver PHASE0 §13).

Actualizar este archivo cuando se resuelva cada decisión.
