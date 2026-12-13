# Estrategia de pruebas de SystemPulse

_Última actualización: 2026-12-13 (fin de la tarea 1.8)._

## Principios

- **Cada tarea termina con todas las pruebas en verde** (regla 6 del brief) y el CI las repite en cada PR.
- **Sin datos simulados en la app** (regla 7). Los *test doubles* viven solo en las pruebas: `#[cfg(test)]` en Rust y `mockIPC` de `@tauri-apps/api/mocks` en Angular.
- **Las pruebas unitarias no bastan para lo que toca la ventana real.** IPC, CSP y ciclo de vida se verifican además en la app de verdad, con los scripts de `scripts/`.

## Checks obligatorios

Son los mismos que ejecuta el CI (`.github/workflows/ci.yml`):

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

Pendiente: es la tarea 1.10 (línea base de la app vacía). Condiciones obligatorias: **portátil enchufado y siempre el mismo plan de energía**, anotando ambos aquí. Hay que medir por separado el proceso Rust y los procesos `msedgewebview2.exe`. Objetivos propuestos en D5: backend < 1 % de CPU y < 40 MB; app completa < 3 % de CPU con la UI visible.

## Pendiente

- Pruebas de integración del núcleo con recolección real (Fase 2, `crates/systempulse-core/tests/`).
- Benchmarks con `criterion` (tarea 2.10).
- Comparación manual de métricas con el Administrador de tareas (criterio del MVP).
- Prueba manual de PDH con Windows en es-MX antes de cerrar la Fase 2.
