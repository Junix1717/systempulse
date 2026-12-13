# Estrategia de pruebas de SystemPulse

_Última actualización: 2026-12-13 (fin de la tarea 2.2)._

## Principios

- **Cada tarea termina con todas las pruebas en verde** (regla 6 del brief) y el CI las repite en cada PR.
- **Sin datos simulados en la app** (regla 7). Los *test doubles* viven solo en las pruebas: `#[cfg(test)]` en Rust y `mockIPC` de `@tauri-apps/api/mocks` en Angular.
- **Las pruebas unitarias no bastan para lo que toca la ventana real.** IPC, CSP y ciclo de vida se verifican además en la app de verdad, con los scripts de `scripts/`.

## Checks obligatorios

Son los mismos que ejecuta el CI (`.github/workflows/ci.yml`):

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
$env:RUSTDOCFLAGS='-D warnings'; cargo doc --workspace --no-deps
cargo test --workspace
cargo deny check
npm run lint
npm run format:check
npm test
npm run build
```

`cargo deny` se instala una vez con `cargo install cargo-deny --locked`; en el CI se usa su action oficial.

## Pruebas automatizadas actuales

### Rust

| Prueba | Archivo | Qué verifica |
| --- | --- | --- |
| Doc-test de `VERSION` | `crates/systempulse-core/src/lib.rs` | La versión tiene formato semver |
| `data_dir_is_inside_local_app_data`, `data_dir_is_none_without_local_app_data`, `logs_dir_is_inside_data_dir` | `crates/systempulse-core/src/paths.rs` | Las rutas salen de `LOCALAPPDATA`; sin la variable (o vacía) se devuelve `None`, no una ruta relativa |
| `writes_events_to_a_daily_log_file` | `src-tauri/src/logging.rs` | El appender crea la carpeta y el archivo `systempulse.AAAA-MM-DD.log`, con el mensaje y sus campos y sin códigos ANSI |
| `default_filter_keeps_own_events_and_drops_noisy_dependencies`, `env_filter_overrides_the_default`, `invalid_env_filter_falls_back_to_default` | ídem | Filtro de niveles por defecto y con `SYSTEMPULSE_LOG` (válido e inválido) |
| `ping_includes_core_version` | `src-tauri/src/commands/system.rs` | `ping` incluye la versión del núcleo |
| `ticker_emits_consecutive_values_and_stops_when_emit_fails` | ídem | El ticker emite 0, 1, 2… y se detiene cuando el envío falla |
| `ticker_does_not_accumulate_delay` | ídem | La temporización por deadline no acumula retraso (~240 ms frente a ~400 ms si lo acumulara) |
| `starting_a_new_ticker_stops_the_previous_one` | ídem | Un heartbeat nuevo detiene al anterior (evita la fuga de hilos) |
| `snapshot_serializes_with_camel_case_keys`, `unavailable_values_are_null_not_zero_or_missing`, `disk_kind_serializes_as_lowercase_string`, `large_byte_counts_survive_as_exact_json_numbers` | `crates/systempulse-core/src/model/mod.rs` | El JSON que recibe el frontend: claves en `camelCase`, `None` como `null` (ni 0 ni campo omitido), `DiskKind` en minúsculas, `u64` como número exacto |
| `export_bindings_*` (8, generadas por ts-rs) | `crates/systempulse-core/src/model/` | Escriben los tipos TS en `src/app/core/generated` |

**Tipos generados actualizados (CI):** después de `cargo test`, el job `rust` comprueba con `git status --porcelain -- src/app/core/generated` que no haya cambios ni archivos nuevos. Si un struct cambia y nadie regenera los tipos, el CI falla. En local: `cargo test` y commitear los `.ts` que cambien.
| `computes_bytes_per_second_from_the_real_elapsed_time`, `unchanged_counter_is_zero_not_none`, `first_reading_has_no_rate`, `counter_going_backwards_has_no_rate`, `zero_elapsed_time_has_no_rate`, `current_reading_before_previous_has_no_rate` | `crates/systempulse-core/src/collect/rate.rs` | `rate_per_sec`: tasa con el tiempo real; sin tráfico es 0 (dato), no `None`; casos sin dato: primera lectura, contador que retrocede, tiempo cero |
| `collector_keeps_its_previous_reading_to_compute_rates`, `collector_error_is_returned_as_is` | `crates/systempulse-core/src/collect/mod.rs` | Un recolector **falso** (`#[cfg(test)]`) usa el contrato `Collector` para guardar su lectura anterior y calcular tasas |
| `unix_millis_counts_from_the_epoch`, `unix_millis_before_the_epoch_is_zero`, `sample_context_now_is_after_2026` | ídem | Marca de tiempo del `SampleContext`; un reloj anterior a 1970 da 0, sin `panic` |
| `os_error_shows_the_code_in_hexadecimal`, `unavailable_error_explains_what_and_why`, `collect_error_is_a_standard_error` | `crates/systempulse-core/src/error.rs` | Mensajes de `CollectError`; implementa `Error + Send + Sync` |
| Doc-tests de `Collector` y `rate_per_sec` | `collect/` | Los ejemplos de la documentación compilan y se cumplen |

**Documentación de la API (CI):** `cargo doc --workspace --no-deps` con `RUSTDOCFLAGS=-D warnings` falla con enlaces rotos o rustdoc mal escrito.

### Angular (Vitest)

| Prueba | Archivo | Qué verifica |
| --- | --- | --- |
| `should create the app` / `should render title` | `src/app/app.spec.ts` | El componente raíz se crea y muestra el título |
| `should render the ping response from the backend` | ídem | La vista muestra la respuesta de `ping` (con `mockIPC`) |
| `stores the ping response and updates the tick from the channel` | `src/app/core/tauri/backend-probe.spec.ts` | El servicio guarda el `pong` y actualiza el contador desde el `Channel` |
| `exposes an error when the backend rejects the call` | ídem | Muestra un error si el backend falla |

## Verificación en la ventana real

Las pruebas unitarias no ejecutan WebView2. Para comprobar la app de verdad, se arranca con el **puerto de depuración de WebView2** y se inspecciona por CDP (Chrome DevTools Protocol) con los scripts de `scripts/`, que no tienen dependencias:

| Script | Qué verifica | Dónde usarlo |
| --- | --- | --- |
| `scripts/verify-heartbeat.mjs <puerto> [--reloads N]` | `ping` responde; el contador avanza unos 3 en 3 s; sigue funcionando tras N recargas; no hay errores en consola | `tauri dev` y build embebido |
| `scripts/measure-consumption.ps1` | Consumo de CPU y RAM del backend y de WebView2 por separado (ver «Mediciones de consumo») | Build de release |
| `scripts/check-csp.mjs <puerto>` | Tauri envía la cabecera CSP; un `<script>` en línea queda bloqueado; Angular carga | **Solo con el build embebido** (en dev la CSP no se aplica) |

### Procedimiento

```powershell
# 1. Build con el frontend embebido (sin instalador)
npm run tauri build -- --debug --no-bundle

# 2. Arrancar la app con el puerto de depuración abierto
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
$app = Start-Process -FilePath target\debug\systempulse.exe -PassThru

# 3. Verificar
node scripts/check-csp.mjs 9222
node scripts/verify-heartbeat.mjs 9222 --reloads 3
(Get-Process -Id $app.Id).Threads.Count   # debe mantenerse estable entre recargas

# 4. Cerrar de forma ordenada (como el botón de cerrar), para que se escriba el
#    último log. Stop-Process mata el proceso sin pasar por RunEvent::Exit.
$app.CloseMainWindow(); $app.WaitForExit(10000)

# 5. Revisar el log: debe tener "SystemPulse starting" y "SystemPulse exiting"
Get-Content "$env:LOCALAPPDATA\SystemPulse\logs\systempulse.*.log" -Tail 20
```

Para `tauri dev`, en lugar de los pasos 1 y 2 se ejecuta `npm run tauri dev` con la misma variable de entorno.

### Trampas conocidas

- **El código evaluado por CDP está exento de la CSP**, así que `eval()` ejecutado desde DevTools no prueba nada. Por eso `check-csp.mjs` inyecta un `<script>` real en el documento.
- **`Log.enable` reenvía mensajes de consola antiguos.** `scripts/cdp.mjs` solo cuenta los errores posteriores a su conexión; si no, la violación provocada a propósito por `check-csp.mjs` aparece como error en el siguiente script.
- **`npm run tauri dev` termina con código 255** al cerrar la ventana o matar el proceso. Es lo normal, no indica un fallo.
- **El proceso del build embebido tiene más hilos que el de `tauri dev`** (24 frente a 12 al medirlo): lo que importa es que el número se mantenga estable entre recargas.

## Resultados registrados

| Fecha | Tarea | Resultado |
| --- | --- | --- |
| 2026-12-13 | 1.4 | `tauri dev` y build embebido: Angular renderiza, sin errores; RSS del proceso Rust ~30 MB. CSP activa (inline bloqueado) |
| 2026-12-13 | 1.8 | Build embebido: se crea `systempulse.2026-12-13.log` al arrancar; registra arranque, `ping`, relevo de heartbeat tras recargar (`generation=1` se detiene al arrancar la 2) y `exiting` al cerrar con `CloseMainWindow` (salida con código 0) |
| 2026-12-13 | 1.7 | `ping` OK; contador +3 en 3,0 s (dev y embebido); tras 3 recargas, hilos estables (12 en dev). Antes de la corrección: +1 hilo por recarga |

## Mediciones de consumo

Objetivos y método: [ADR 0005](adr/0005-objetivos-de-consumo.md) (D5). Backend < 1 % de CPU y < 40 MB de working set; app completa < 3 % de CPU con la UI visible en Overview, a 1 Hz; WebView2 < 250 MB de memoria privada con la UI completa. Se **exigen** en las tareas 3.5 y 4.8; antes solo se registran.

### Procedimiento

```powershell
npm run tauri build -- --no-bundle          # build de release con el frontend embebido
powershell -ExecutionPolicy Bypass -File scripts\measure-consumption.ps1
```

El script:
- Se niega a medir con batería (salvo con `-AllowBattery`, que no vale para registrar resultados) y anota el plan y el modo de energía.
- Hace 3 tandas: 30 s de calentamiento y 120 s de medición cada una. Da la mediana.
- Cierra la app de forma ordenada al final de cada tanda.

**Condiciones fijas:** portátil enchufado, plan **Balanced** y modo **Equilibrado**, y sin actividad pesada en el equipo durante la medición (sin compilar ni reproducir vídeo).

**Resolución:** Windows contabiliza el tiempo de CPU de un proceso por *ticks* del reloj (~15,6 ms). Un proceso que trabaja en ráfagas de microsegundos puede acumular 0 ticks en 120 s. Un «0 %» significa «por debajo de lo que se puede medir así» (del orden de < 0,01 %), no exactamente cero.

### Resultados

| Fecha | Tarea | Build | Condiciones | Backend CPU | Backend RAM (WS / privada) | WebView2 CPU | WebView2 RAM (WS / privada) | Total CPU |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-13 | 1.10 línea base (app vacía: ventana con `ping` y heartbeat a 1 Hz) | release, 8,6 MB | Enchufado; Balanced / Equilibrado | 0 % (< 0,01 %) | 31,7 / 9,2 MB | 0,07 % | 349,7 / 142,6 MB (6 procesos) | 0,07 % |

Valores por tanda de la línea base (CPU de WebView2): 0,072 %, 0,141 % y 0,024 %. La RAM fue estable entre tandas (±1 MB).

Lectura de la línea base:
- **Backend:** ya está por debajo del objetivo de 40 MB. Todavía no recolecta métricas, así que la Fase 2 dirá cuánto añade el sampler.
- **WebView2:** ocupa unas 11 veces más RAM que el backend (6 procesos: navegador, GPU, red, almacenamiento y renderizador). Es el riesgo R1. Su CPU en reposo es mínima, pero la interfaz actual solo actualiza un número por segundo; los gráficos de la Fase 3 serán la prueba real.
- El *working set* de WebView2 incluye páginas compartidas con otros procesos, como las DLL de Edge. La memoria privada (142,6 MB) es la parte que realmente se le atribuye.

## Pendiente

- Pruebas de integración del núcleo con recolección real (Fase 2, `crates/systempulse-core/tests/`).
- Benchmarks con `criterion` (tarea 2.10).
- Comparación manual de métricas con el Administrador de tareas (criterio del MVP).
- Prueba manual de PDH con Windows en es-MX antes de cerrar la Fase 2.
