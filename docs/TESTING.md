# Estrategia de pruebas de SystemPulse

_Última actualización: 2026-12-13 (tarea 2.3)._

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
| `snapshot_serializes_with_camel_case_keys`, `unavailable_values_are_null_not_zero_or_missing` (incluye `nominalFreqMhz` y `effectiveFreqMhz`), `disk_kind_serializes_as_lowercase_string`, `large_byte_counts_survive_as_exact_json_numbers` | `crates/systempulse-core/src/model/mod.rs` | El JSON que recibe el frontend: claves en `camelCase`, `None` como `null` (ni 0 ni campo omitido), `DiskKind` en minúsculas, `u64` como número exacto |
| `export_bindings_*` (8, generadas por ts-rs) | `crates/systempulse-core/src/model/` | Escriben los tipos TS en `src/app/core/generated` |
| `computes_bytes_per_second_from_the_real_elapsed_time`, `unchanged_counter_is_zero_not_none`, `first_reading_has_no_rate`, `counter_going_backwards_has_no_rate`, `zero_elapsed_time_has_no_rate`, `current_reading_before_previous_has_no_rate` | `crates/systempulse-core/src/collect/rate.rs` | `rate_per_sec`: tasa con el tiempo real; sin tráfico es 0 (dato), no `None`; casos sin dato: primera lectura, contador que retrocede, tiempo cero |
| `collector_keeps_its_previous_reading_to_compute_rates`, `collector_error_is_returned_as_is` | `crates/systempulse-core/src/collect/mod.rs` | Un recolector **falso** (`#[cfg(test)]`) usa el contrato `Collector` para guardar su lectura anterior y calcular tasas |
| `unix_millis_counts_from_the_epoch`, `unix_millis_before_the_epoch_is_zero`, `sample_context_now_is_after_2026` | ídem | Marca de tiempo del `SampleContext`; un reloj anterior a 1970 da 0, sin `panic` |
| `os_error_shows_the_code_in_hexadecimal`, `unavailable_error_explains_what_and_why`, `collect_error_is_a_standard_error` | `crates/systempulse-core/src/error.rs` | Mensajes de `CollectError`; implementa `Error + Send + Sync` |
| Doc-tests de `Collector` y `rate_per_sec` | `collect/` | Los ejemplos de la documentación compilan y se cumplen |
| `rate_counter_has_no_value_after_the_first_sample`, `rate_counter_has_a_value_after_the_second_sample`, `wildcard_counter_returns_one_value_per_instance`, `unknown_counter_is_an_os_error`, `counter_id_from_another_query_is_rejected` | `crates/systempulse-core/src/collect/pdh.rs` | Envoltorio PDH contra los contadores **reales**: sin dato tras la primera muestra, con dato tras la segunda, comodín `(*)`, contador inexistente = `CollectError::Os` |
| `every_logical_processor_has_a_positive_base`, `base_does_not_change_between_reads` | `crates/systempulse-core/src/collect/power.rs` | Base por núcleo con `CallNtPowerInformation`: un valor por procesador lógico y estable entre lecturas |
| `processor_number_parses_group_and_index`, `totals_are_not_processors`, `processors_are_sorted_numerically_not_as_text`, `processors_of_a_second_group_come_after_the_first`, `usage_is_clamped_to_0_100`, `mhz_are_rounded_and_validated`, `usage_reads_processor_time_like_task_manager`, `missing_optional_counter_is_none_not_an_error`, `mean_base_of_a_hybrid_cpu`, `a_failing_field_is_reported_once` | `crates/systempulse-core/src/collect/cpu.rs` | Orden numérico de las instancias de PDH (`0,10` después de `0,2`), recorte a 0–100, validación de MHz (0 o negativo = `None`), uso con `% Processor Time`, contador de frecuencia inexistente = `None` (no error), media de bases de una CPU híbrida y un solo `warn!` por campo que falla |
| `filetime_halves_are_joined`, `usage_is_the_non_idle_share_of_kernel_plus_user`, `fully_idle_and_fully_busy`, `no_elapsed_time_is_not_a_value`, `a_counter_going_backwards_is_not_a_value`, `idle_larger_than_total_is_not_a_value`, `real_times_only_move_forward` | `crates/systempulse-core/src/collect/systimes.rs` | Respaldo `GetSystemTimes` (tarea 3.10): uso = no ocioso ÷ (kernel + usuario); 0 % y 100 %; sin delta, con un contador que retrocede o con más tiempo ocioso que total = `None`; lectura **real** que solo avanza |
| `pdh_wins_and_the_fallback_only_fills_gaps`, `pdh_and_system_times_agree` | `crates/systempulse-core/src/collect/cpu.rs` | `choose_total` en las 4 combinaciones (PDH siempre gana); concordancia **real** de PDH y `GetSystemTimes` en los mismos intervalos, 15 muestras en reposo y 15 con la mitad de los procesadores ocupados: mediana de la diferencia ≤ 2 puntos y al menos el 80 % de las muestras a ≤ 5 (tolera atípicos sueltos con batería) |
| `cpu_usage_source_serializes_as_camel_case_string` | `crates/systempulse-core/src/model/mod.rs` | `totalSource` llega como `"pdh"` o `"systemTimes"` |
| `cpu_collector_reads_real_metrics`, `consecutive_samples_keep_producing_values`, `static_info_describes_this_machine` | `crates/systempulse-core/tests/cpu.rs` (integración) | Criterio de la 2.3 con datos **reales**: uso en 0–100, un valor por procesador lógico (= `available_parallelism`), frecuencias efectiva y nominal > 0, nominal ≤ base, físicos ≤ lógicos, base = mayor base por núcleo |
| `performance_info_is_consistent`, `page_files_fit_inside_the_commit_limit`, `pages_are_converted_to_bytes_without_overflow` | `crates/systempulse-core/src/collect/psapi.rs` | `GetPerformanceInfo` y `EnumPageFilesW` reales: página de 4 KiB, disponible ≤ total, commit ≤ límite, límite ≥ RAM, paginación dentro del límite; conversión de páginas a bytes sin desbordamiento |
| `collects_consistent_values` | `crates/systempulse-core/src/collect/memory.rs` | Usada + disponible = total, commit ≤ límite, paginación usada ≤ tamaño |
| `memory_matches_an_independent_windows_api`, `memory_invariants_hold_over_several_samples` | `crates/systempulse-core/tests/memory.rs` (integración) | Criterio de la 2.4 con datos **reales**: total idéntico al de `GlobalMemoryStatusEx` (vía sysinfo, otra API), disponible a ±256 MB; invariantes en 3 muestras seguidas |
| `rates_come_from_the_previous_reading_of_the_same_volume`, `a_new_volume_starts_without_rates_and_a_removed_one_is_forgotten`, `a_counter_that_goes_back_gives_no_rate`, `zero_capacity_means_unavailable_not_zero`, `volume_ids_drop_the_trailing_backslash`, `removable_wins_over_the_technology` | `crates/systempulse-core/src/collect/disk.rs` | Lógica por volumen con lecturas simuladas: tasas, volumen que aparece (sin tasas) y desaparece (se olvida), contador que retrocede, capacidad 0 = `null` (un disco lleno sí da 0 libre), `id` y tipo |
| `lists_the_system_volume_with_capacity`, `writing_a_file_raises_the_write_rate_of_its_volume` | `crates/systempulse-core/tests/disk.rs` (integración) | Criterio de la 2.5 con datos **reales**: el volumen del sistema aparece con capacidad; escribir 64 MB en `%TEMP%` (con `sync_all`) sube la escritura de **ese** volumen en ≥ 90 % de lo escrito. Borra el archivo |
| `reads_the_interface_table`, `guids_are_formatted_like_windows`, `wide_strings_stop_at_the_first_nul` | `crates/systempulse-core/src/collect/iphlp.rs` | `GetIfTable2` real (incluye la loopback, GUID de 36 caracteres), formato del GUID y cadenas UTF-16 de tamaño fijo |
| `only_physical_active_interfaces_are_listed`, `rates_come_from_the_previous_reading_of_the_same_guid`, `an_interface_that_goes_down_is_forgotten`, `interfaces_are_sorted_by_name` | `crates/systempulse-core/src/collect/network.rs` | Filtro con filas simuladas (Hyper-V, miniport WAN activo, filtro NDIS, loopback y Ethernet desconectada quedan fuera), tasas por GUID aunque se renombre la interfaz, interfaz que se desactiva y vuelve |
| `listed_interfaces_are_consistent`, `sending_traffic_raises_the_transmitted_bytes` | `crates/systempulse-core/tests/network.rs` (integración) | Datos **reales**: interfaces con GUID y sin loopback; enviar 2,8 MB por UDP a `192.0.2.1` (RFC 5737, reservada: no llega a ningún servicio) sube el total enviado. Si no hay interfaz física o ruta por defecto (algunas VM de CI), no mide nada |
| `reserved_times_match_get_process_times`, `reserved_private_working_set_matches_get_process_memory_info`, `lists_well_known_processes`, `a_tiny_buffer_grows_until_it_fits`, `own_process_detail_is_readable`, `missing_process_gives_no_detail_and_no_panic`, `logical_processors_is_positive` | `crates/systempulse-core/src/collect/ntproc.rs` | Datos **reales**: los campos de `Reserved1` (hora de creación, tiempo de CPU, conjunto de trabajo privado) coinciden con `GetProcessTimes` y `GetProcessMemoryInfo` para el propio proceso; `System` (PID 4) aparece; el búfer crece si no basta; ruta y usuario del propio proceso; un PID inexistente no da detalle ni pánico |
| `cpu_is_normalized_by_logical_processors`, `first_sample_of_a_process_has_no_cpu`, `a_reused_pid_does_not_inherit_the_old_cpu_time`, `the_idle_process_is_not_listed`, `a_parent_must_be_alive_and_older_than_the_child`, `filetimes_convert_to_unix_milliseconds` | `crates/systempulse-core/src/collect/process.rs` | Lógica con filas simuladas: normalización (un núcleo de 12 = 8,3 %, tope de 100), `null` en la primera muestra, PID reutilizado, PID 0 fuera, padre vivo y más antiguo, conversión de `FILETIME` |
| `processes_add_up_to_the_total_cpu`, `a_busy_thread_shows_up_in_its_own_process`, `services_of_other_users_have_cpu_and_memory`, `detail_of_own_process_is_complete`, `protected_processes_give_partial_detail_without_panicking` | `crates/systempulse-core/tests/process.rs` (integración) | Datos **reales**: la suma del CPU de los procesos está a ±10 puntos del total de PDH en la misma ventana, con un hilo ocupado (criterio de aceptación de la 2.7); ese hilo aparece en el propio proceso; los `svchost.exe` tienen CPU y memoria sin elevación; detalle completo del propio proceso y parcial, sin pánico, de `System` |
| `keeps_only_the_newest_items`, `zero_capacity_keeps_one`, `copies_share_the_same_allocation`, `empty_ring_has_no_latest` | `crates/systempulse-core/src/engine/ring.rs` | Ring buffer: desplaza al más viejo, capacidad mínima 1, las copias comparten el `Arc` |
| `publishes_snapshots_to_subscribers_in_order`, `the_ring_keeps_the_last_snapshots`, `failed_cycles_are_counted_and_skipped`, `slow_cycles_skip_missed_deadlines_instead_of_bursting`, `deadlines_do_not_drift`, `shutdown_returns_promptly_even_with_a_long_interval`, `a_failing_source_is_reported_by_spawn`, `a_panicking_source_is_reported_by_spawn`, `dropping_the_sampler_stops_the_thread` | `crates/systempulse-core/src/engine/sampler.rs` | Con una fuente **simulada** (solo en `#[cfg(test)]`) e intervalos de 5–50 ms: orden de publicación, ring, ciclos fallidos, plazos saltados sin ráfagas, retraso que no crece, apagado inmediato y errores de arranque. Sin fallos en 30 ejecuciones seguidas y 10 con el equipo al 100 % de CPU |
| `the_interval_changes_without_restarting_the_thread`, `a_zero_interval_is_rejected` | `crates/systempulse-core/src/engine/sampler.rs` | **Tarea 3.12** con fuente falsa: de 20 a 80 ms y vuelta, la separación entre snapshots sigue al intervalo nuevo y el contador de llamadas de la fuente no vuelve a empezar (mismo hilo, mismos recolectores); `set_interval` con el mismo valor devuelve `false`; cero hace `panic`. Repetida 15 veces sin fallos |
| `the_interval_goes_from_one_to_two_seconds_and_back` | `crates/systempulse-core/tests/interval.rs` (integración) | **Criterio de la 3.12** con los recolectores **reales**: tras el plazo ya programado, llegadas a 1,8–2,3 s con 2 s y a 0,8–1,3 s al volver a 1 s; sin ciclos fallidos ni plazos saltados (~13 s) |
| `a_missing_file_gives_the_defaults`, `saved_settings_are_read_back`, `saving_replaces_the_previous_file`, `saving_creates_the_folder`, `a_corrupt_file_gives_the_defaults_and_is_left_alone`, `an_interval_out_of_range_is_clamped_when_read`, `missing_fields_take_their_defaults_and_unknown_ones_are_ignored`, `invalid_settings_are_not_saved`, `the_json_is_camel_case` | `crates/systempulse-core/src/config.rs` | **Tarea 3.12**, en una carpeta temporal propia: archivo ausente o corrupto (JSON roto, otro tipo, enum desconocido, vacío) → valores por defecto sin tocar el archivo; guardar y leer de vuelta, sustituir, crear la carpeta, sin temporal sobrante; intervalo fuera de rango ajustado al leer y rechazado al guardar; JSON en `camelCase`. El `warn!` se comprueba en la app real (`verify-settings.mjs`) |
| `an_empty_database_gets_every_table`, `migrating_again_does_nothing`, `an_existing_database_only_gets_what_is_missing_and_keeps_its_data`, `a_migration_that_fails_halfway_leaves_no_changes`, `versions_out_of_range_are_rejected`, `the_schema_rejects_invalid_rows` | `crates/systempulse-core/src/store/schema.rs` | **Criterio de la 4.1:** migraciones sobre una base vacía y una con datos; una que falla a la mitad deshace todo y, corregida, continúa; restricciones del esquema |
| `a_new_database_is_created_with_its_folder_and_configuration`, `reopening_keeps_the_data_and_the_version`, `a_newer_database_is_rejected_without_touching_it`, `a_file_that_is_not_a_database_is_an_error_and_is_left_alone`, `opening_at_the_same_time_migrates_once` | `crates/systempulse-core/src/store/mod.rs` | `store::open` con archivos reales (WAL y bloqueos no existen en `:memory:`): los seis `PRAGMA`, una base más nueva o un archivo ajeno quedan idénticos byte a byte, y 4 conexiones a la vez sobre una base nueva (0 fallos en 200 repeticiones, 2026-12-24) |
| 8 pruebas de `store::window` | `crates/systempulse-core/src/store/window.rs` | Ventanas alineadas, media y máximo, `null` que no cuenta como 0, huecos sin ventanas inventadas, ajustes y saltos del reloj, máximo del total por muestra, identidad de unidades e interfaces |
| 14 pruebas de `store::writer` | `crates/systempulse-core/src/store/writer.rs` | **Criterio de la 4.2** (PHASE4 §5): 720 muestras de 5 s → 720 filas; cada columna con su valor; lotes; disco lleno (`max_page_count`); base bloqueada; descarte contado tras 1 h; base dañada al abrir y al escribir; copias nunca sustituidas; base más nueva; dos instancias y relevo; reloj que retrocede; `Lagged` con y sin pérdida |
| 7 pruebas de `store::rollup` | `crates/systempulse-core/src/store/rollup.rs` | **Criterio de la 4.3:** 20.000 ventanas pseudoaleatorias (semilla fija) con `NULL`, huecos, minutos incompletos y dispositivos que desaparecen; las seis tablas frente a SQL de referencia escrito a mano, columna a columna; un caso con números a mano; cortar a mitad, ir por tramos, repetir y empezar de cero dan lo mismo; un agregado no se sustituye por otro más pobre; la lectura por dispositivo usa la clave primaria |
| 8 pruebas de `store::retention` | `crates/systempulse-core/src/store/retention.rs` | **Criterio de la 4.4**, con datos sintéticos: cada nivel conserva exactamente su plazo; nada sin agregar se borra; el archivo encoge y `integrity_check` da `ok`; el trabajo se reparte y se retoma; un reloj un año adelantado no borra datos válidos, ni al corregirlo; sesiones semanales cortas no acumulan filas; los borrados usan la clave primaria |
| 8 pruebas de `store::query` | `crates/systempulse-core/src/store/query.rs` | **Criterio de la 4.5:** 31 días con huecos y `NULL`; puntos y estadísticas de los cuatro rangos, en total y por dispositivo, frente a SQL escrito aparte; rejilla alineada y ≤ 2.000 puntos con ventanas de 1 a 60 s; solo se rellenan los huecos falsos; estadísticas por hora si faltan minutos; base ausente, sin esquema o más nueva; leer con el escritor en mitad de una transacción; uso de la clave primaria |
| `retention_runs_at_startup_and_then_waits` | `crates/systempulse-core/src/store/writer.rs` | Se aplica al arrancar y no se repite en cada lote |
| `minutes_and_hours_are_aggregated_as_they_complete`, `windows_added_to_an_aggregated_hour_update_it`, `a_failed_rollup_is_retried_without_losing_windows` | `crates/systempulse-core/src/store/writer.rs` | Agregados lote a lote y tras reiniciar en mitad de un minuto; reloj que retrocede; un fallo al agregar no pierde ni duplica ventanas |
| `real_metrics_are_saved_and_the_last_window_is_flushed_on_close`, `a_killed_process_leaves_a_consistent_database` | `crates/systempulse-core/tests/store.rs` | Hilo completo con métricas reales y cierre en < 1 s. La segunda se lanza a sí misma como proceso hijo que escribe sin parar, lo mata 3 veces y comprueba `integrity_check`, que no hay ventanas a medias, que cada muestra anterior a `until_ts` está una vez en los agregados y que el bloqueo se libera |
| `the_sampler_publishes_real_snapshots_on_schedule` | `crates/systempulse-core/tests/sampler.rs` (integración) | Recolectores **reales** a 500 ms: 5 snapshots con CPU, memoria y discos, en orden y a tiempo; ring lleno; ningún ciclo fallido |
| `without_topic_subscribers_processes_are_not_collected`, `a_topic_subscription_turns_processes_on_and_dropping_it_off`, `processes_stay_on_while_any_subscription_remains`, `the_ring_never_keeps_processes`, `a_subscription_outliving_the_sampler_is_harmless` | `crates/systempulse-core/src/engine/sampler.rs` (unitarias, fuente simulada) | Tarea 2.9: sin suscriptores la fuente no recolecta procesos (contador propio y `process_samples` a 0); la suscripción los activa y soltarla los desactiva; con dos, siguen hasta soltar la última; el ring nunca guarda procesos. Sin fallos en 20 ejecuciones seguidas |
| `every_open_stream_receives_snapshots`, `only_streams_that_asked_for_processes_get_them`, `closing_a_stream_stops_delivery_and_releases_its_topic`, `a_sink_without_receiver_closes_its_stream`, `close_all_closes_every_stream`, `pausing_stops_delivery_without_closing_streams`, `pausing_releases_process_topics_until_resumed`, `ids_are_unique`, `the_hub_thread_ends_after_the_sampler_shuts_down` | `crates/systempulse-core/src/engine/stream.rs` | **Criterio de la 3.11** con fuente y sink **falsos**: cada stream recibe; los procesos solo llegan a quien los pidió; al cerrar deja de recibir y la suscripción al tema se suelta en ese momento; un sink sin receptor cierra su stream; el hilo de reparto termina tras apagar el sampler aunque haya un stream con procesos. **Pausa (3.8):** en pausa no se recibe nada ni crece `sent`, los streams siguen abiertos; las suscripciones a procesos se sueltan y vuelven al reanudar (también las de un stream abierto en pausa). Repetidas 25 veces sin fallos |
| `receivers_see_the_shutdown_even_with_a_live_topic_subscription` | `crates/systempulse-core/src/engine/sampler.rs` | Con una `TopicSubscription` viva, los receptores reciben `Closed` al apagar el sampler (antes se habrían quedado esperando para siempre) |
| `a_processes_stream_turns_collection_on_and_closing_it_turns_it_off` | `crates/systempulse-core/tests/stream.rs` (integración) | **Criterio de la 3.11** con los recolectores reales a 500 ms: el stream con procesos recibe listas de más de 10; el de sistema nunca; al cerrarlo, `process_samples` deja de crecer |
| `processes_are_collected_only_while_subscribed` | `crates/systempulse-core/tests/sampler.rs` (integración) | **Criterio de la 2.9** con los recolectores reales a 500 ms: sin suscriptores, `process_samples` = 0; con uno, llega la lista (> 10 procesos, con % de CPU, sin PID 0) desde el segundo ciclo; al soltarla, el contador deja de crecer |

**Tipos generados actualizados (CI):** después de `cargo test`, el job `rust` comprueba con `git status --porcelain -- src/app/core/generated` que no haya cambios ni archivos nuevos. Si un struct cambia y nadie regenera los tipos, el CI falla. En local: `cargo test` y commitear los `.ts` que cambien.

**Documentación de la API (CI):** `cargo doc --workspace --no-deps` con `RUSTDOCFLAGS=-D warnings` falla con enlaces rotos o rustdoc mal escrito.

### Angular (Vitest)

| Prueba | Archivo | Qué verifica |
| --- | --- | --- |
| `applies a theme to the document on start` | `src/app/app.spec.ts` | El componente raíz aplica un tema (`data-theme`) al arrancar |
| `OverviewPage` | `src/app/features/overview/overview-page.spec.ts` | Vista general: totales de disco y red, datos del equipo y tiempo encendido; sin dato muestra «—» con su motivo, nunca 0; errores del backend visibles |
| `CpuPage`, `baseByKind` | `src/app/features/cpu/cpu-page.spec.ts` | Vista CPU: cifras, base por tipo de núcleo (P/E solo en CPU híbridas), «—» con su motivo y nunca 0, cuadrícula con huecos si falta el uso por núcleo, marca y aviso de las muestras de respaldo, y cambio de 60 s a 5 min |
| `MemoryPage` | `src/app/features/memory/memory-page.spec.ts` | Vista Memoria: memoria física, comprometida y archivo de paginación; distingue «no se pudo leer» de «no hay archivo de paginación»; nota sobre el Administrador de tareas |
| `StoragePage`, `describeVolume` | `src/app/features/storage/storage-page.spec.ts` | Vista Almacenamiento: capacidad y actividad por volumen; un pendrive aparece, se elige y al quitarlo se vuelve a otro volumen; capacidad o velocidad desconocidas como «—», nunca 0; aviso por encima del 90 % |
| `NetworkPage` | `src/app/features/network/network-page.spec.ts` | Vista Red: bits/s y totales por interfaz; suma de todas solo con varias; elección del gráfico; «Sin red activa» |
| `ProcessesPage`, `matchesQuery`, `formatStart` | `src/app/features/processes/processes-page.spec.ts` | Vista Procesos: orden inicial por CPU, CPU desconocida como «—»; búsqueda por nombre o principio del PID y orden por columna; el detalle se pide una vez por proceso elegido y el consumo sigue en vivo; padre que se puede abrir; «Parcial» sin error; proceso terminado, desaparecido o detalle con error |
| `HistoryPage` (10 pruebas) | `src/app/features/history/history-page.spec.ts` | **Tarea 4.6:** cifras en las unidades elegidas; media y máximo con huecos; una consulta por cambio de rango o dispositivo y una por minuto; se descarta la respuesta atrasada; vuelta al total si la unidad no tiene datos; vacío, error con «Reintentar» y avisos de cada estado; zoom compartido |
| `a_shorter_retention_is_applied_with_the_next_sample`, `the_width_changes_without_losing_samples`, `mixed_windows_use_the_longest_as_the_step`, `disk_usage_adds_the_database_and_its_wal` | `crates/systempulse-core/src/store/` | **Tarea 4.7:** la retención reducida borra al momento y solo su nivel; cambiar la ventana no pierde muestras ni repite horas; el gráfico de 1 h no inventa huecos |
| `storage_values_out_of_the_list_never_keep_less_than_asked`, `storage_values_out_of_the_list_are_not_saved`, `the_defaults_match_the_store` | `crates/systempulse-core/src/config.rs` | **Tarea 4.7:** valores no admitidos en el archivo y desde la interfaz; con el archivo dañado, retención máxima |
| `leaves the plain wheel to the page…`, `historyLabel shows the date at midnight…` | `src/app/shared/components/chart.spec.ts` | La rueda sin Ctrl no llega a ECharts; rótulos del eje del historial |
| `asks for the history with the names the Rust command expects` | `src/app/core/tauri/telemetry.service.spec.ts` | `getHistory` envía `range`, `disk` y `network`, con `null` para el total |
| Stores: `updates with every message and subscribes only once`, `merges the preloaded history with live snapshots…`, `keeps updating when Windows sets the clock back`, `never keeps more samples than its capacity`, `keeps the live data if the history cannot be read`, `fills the gap left while the window was minimized`, `does not take a slower interval or a clock change for a gap` | `src/app/core/stores/stores.spec.ts` | `TelemetryStore` con `mockIPC`; desde la 3.8, el relleno con `get_recent` tras un salto de tiempo (en orden, sin duplicados) y que ni el reloj que retrocede ni un salto corto lo disparen |
| `opens the process stream with the view and closes it when leaving`, `closes the process stream even when leaving before the backend answers`, `delivers nothing after closing a stream…` | ídem | Ciclo de vida del stream de procesos |
| `SeriesBuffer` y `SeriesGroup` (5 pruebas) | `src/app/core/series/series.spec.ts` | Capacidad, orden, huecos distintos de 0 y series alineadas cuando aparecen y desaparecen dispositivos |
| `keeps one telemetry subscription when coming back to a view` | `src/app/layout/shell.spec.ts` | Volver a la vista general no abre otro stream |
| `lists the 11 sections and opens the overview by default`, `marks the sections outside the MVP as coming soon, and they still open`, `Ctrl+1…8 open the MVP sections`, `collapses to icons with its button, keeping every link labelled`, `starts collapsed in a narrow window` | `src/app/layout/shell.spec.ts` | Shell con las rutas reales (`RouterTestingHarness`): 11 secciones, 4 «Próximamente» navegables, atajos (y que sin Ctrl no navegan), plegado con `aria-expanded` y `aria-label` en cada enlace, y plegado automático con un `matchMedia` falso |
| `follows Windows in system mode, also when Windows changes`, `a fixed mode ignores Windows`, `syncs the native title bar with the chosen mode` | `src/app/core/theme/theme.service.spec.ts` | `data-theme` sigue a `prefers-color-scheme` (con un `matchMedia` falso) salvo con un modo fijo; `set_window_theme` recibe el modo |
| `format` (unidades binarias y decimales, cambio de unidad al redondear, bytes/s → bits/s, sin dato → `null` o «—»; desde la 3.9, red en bits o bytes y `metricFormat`/`networkScale` con las unidades elegidas) | `src/app/shared/pipes/format.spec.ts` | Formatos y pipes de la 3.4 |
| `SettingsStore` (5 pruebas) | `src/app/core/stores/settings.store.spec.ts` | **Tarea 3.9** con un backend falso (`mockIPC`): valores por defecto hasta cargar, una sola carga, el tema pasa a `ThemeService`; un cambio se guarda sobre los ajustes vigentes y cambia los formatos; un rechazo no cambia nada y explica el motivo; dos cambios seguidos se guardan en orden, el segundo sobre el primero; sin backend, valores por defecto y aviso |
| `SettingsPage` (6 pruebas) y `switches to decimal units as soon as they are chosen` (Memoria) | `src/app/features/settings/settings-page.spec.ts`, `src/app/features/memory/memory-page.spec.ts` | **Tarea 3.9**: marca lo guardado; cada opción pulsada se guarda y se aplica; un guardado rechazado deja marcado el valor guardado y muestra el error; un intervalo del archivo que no está en la lista aparece como opción; todo deshabilitado sin ajustes; la vista Memoria cambia de unidades sin recargar |
| `SettingsPage`, historial (5 pruebas) | `src/app/features/settings/settings-page.spec.ts` | **Tarea 4.7:** tamaño en las unidades elegidas o por qué falta; aumentar la retención no pregunta; reducirla solo se guarda al confirmar; cancelar o pulsar otro ajuste vuelve a marcar lo guardado |
| `lineSegments`, `Sparkline`, `Gauge`, `MetricCard`, `CoreGrid`, `Unavailable` | `src/app/shared/components/components.spec.ts` | Componentes SVG de la 3.4: un hueco parte la línea y nunca es 0; 0 % distinto de «sin dato»; P/E solo en CPU híbridas; 64 procesadores; lista de núcleos vacía |
| `Chart` y `chart scales` | `src/app/shared/components/chart.spec.ts` | ECharts con un doble de `init`: una sola instancia por gráfico, `dispose` al destruirlo, huecos como `null`, muestra suelta visible, ventana de tiempo, cambio de tema y máximos del eje |
| `sortRows` y `DataTable` | `src/app/shared/components/data-table.spec.ts` | Solo se crean las filas visibles; orden con los `null` al final; la selección sigue a la fila; teclado, también si la fila seleccionada desaparece |
| `switches the theme from its buttons`, `draws a gap in the sample charts instead of a zero`, `explains every unavailable value` | `src/app/features/styleguide/styleguide-page.spec.ts` | Página de muestra: conmutador de tema, huecos sin dibujar como 0 y «—» siempre con motivo |

## Verificación en la ventana real

Las pruebas unitarias no ejecutan WebView2. Para comprobar la app de verdad, se arranca con el **puerto de depuración de WebView2** y se inspecciona por CDP (Chrome DevTools Protocol) con los scripts de `scripts/`, que no tienen dependencias:

| Script | Qué verifica | Dónde usarlo |
| --- | --- | --- |
| `scripts/verify-stream.mjs <puerto> [--reloads N]` | `get_static_info` responde; llegan unos 3 snapshots reales en 3 s; tras cada una de N recargas, el stream anterior ya está cerrado (`unsubscribe` de su id da `false`) y solo queda el nuevo, con el historial precargado; la vista Procesos recibe la lista y cierra su stream al salir, también entrando y saliendo 5 veces seguidas; no hay errores en consola | `tauri dev` y build embebido |
| `scripts/verify-overview.mjs <puerto> [--screenshots <carpeta>]` | Cada tarjeta de la vista general muestra el valor del último snapshot del backend, con un formateador independiente; los valores cambian solos; datos del equipo; nada se recorta en la ventana mínima | Build embebido |
| `scripts/verify-cpu-memory.mjs <puerto> [--screenshots <carpeta>]` | Vistas CPU y Memoria: cada cifra coincide con el backend y con PDH y WMI leídos a la vez (uso de CPU: media de los mismos segundos que PDH, ≤ 3 puntos; velocidad ≤ 0,1 GHz; memoria: redondeo de 0,05 GB + 256 MB para lo que cambia, 1 MB para lo fijo); modelo y núcleos frente a `Win32_Processor`; P/E; el gráfico pinta y el selector responde; nada se recorta en la ventana mínima | Build embebido |
| `scripts/verify-storage-network.mjs <puerto> [--screenshots <carpeta>]` | Almacenamiento: volúmenes, etiqueta y capacidad frente a WMI `Win32_LogicalDisk`; lectura y escritura frente a PDH `LogicalDisk` mientras escribe 512 MB en `%TEMP%` (medias de los mismos segundos, 15 % + 1 MB/s). Red: interfaces, nombre, adaptador y totales frente a `Get-NetAdapter` y `Get-NetAdapterStatistics`; bajada y subida frente a PDH `Network Interface` con pings grandes al router (15 % + 50 KB/s). Todo frente al backend; nada se recorta en la ventana mínima | Build embebido |
| `scripts/verify-removable.mjs <puerto> [--minutes N]` | Un pendrive que conecta y quita una persona aparece como «Extraíble» con la capacidad de WMI, se puede elegir y desaparece sin recargar la página ni cambiar de stream | Build embebido, con un pendrive |
| `scripts/verify-processes.mjs <puerto> [--screenshots <carpeta>]` | Lanza procesos `ping` ociosos hasta pasar de 500 (y los cierra al acabar). Filas frente a `Get-Process`; el DOM solo tiene las visibles; scroll con `Input.synthesizeScrollGesture` contando fotogramas con `requestAnimationFrame` (> 50 fps); búsqueda y orden hasta el primer fotograma correcto (< 100 ms); detalle de la propia app frente a `Get-Process`, `Win32_Process` y PDH `Working Set - Private`; System (PID 4) «Parcial» sin error; nada se recorta en la ventana mínima. La ventana debe estar a la vista | Build embebido |
| `scripts/verify-settings.mjs <exe> <puerto>` | Arranca la app él mismo (tres veces). En caliente, `update_settings` a 2 s: el archivo lo guarda, el log dice `intervalo del sampler cambiado`, las muestras llegan cada ~2 s con el mismo stream; 400 ms se rechaza sin cambiar nada; tras reiniciar arranca a 2 s (`interval_ms=2000` en el log) y vuelve al original en caliente; con un `settings.json` corrupto arranca con los valores por defecto y la retención máxima, avisa con `WARN` y no toca el archivo; se cierra en orden cada vez. Usa una carpeta de datos temporal. Se niega a empezar con otra instancia abierta | Build embebido |
| `scripts/verify-settings-view.mjs <exe> <puerto>` | Arranca la app él mismo (dos veces) desde un `settings.json` vacío. Abre Configuración desde la barra lateral (marca los valores por defecto) y pulsa tema oscuro, unidades decimales, red en bytes/s e intervalo de 2 s, como un usuario: el archivo los guarda todos; `data-theme` pasa a `dark`; en la vista general, la tarjeta de memoria pasa de GB binarios a decimales (total frente al backend) y la de red de bps a B/s; el minigráfico pasa de 60 a 30 muestras de ancho (60 s a 2 s); las muestras llegan cada ~2 s con el mismo stream. Tras reiniciar: tema oscuro, GB decimales y la vista con las cuatro opciones marcadas. Sin errores de consola; cierres ordenados. Usa una carpeta de datos temporal | Build embebido |
| `scripts/verify-storage-settings.mjs <exe> <puerto> [--screenshot <png>]` | Arranca la app él mismo con `SYSTEMPULSE_DATA_DIR` en una carpeta temporal y 31 días sintéticos (`history-fixture.mjs`). Pulsa los ajustes del historial y comprueba con SQL aparte: tamaño, cancelar y confirmar la retención, que solo se borre ese nivel, ventanas de 1 y 15 s sin muestras perdidas, y todo tras reiniciar. Dura ~70 s | Build embebido |
| `scripts/verify-store.mjs <exe> <puerto>` | Arranca la app él mismo, dos veces a la vez, con `SYSTEMPULSE_DATA_DIR` en una carpeta temporal. Compara cada fila de `system_raw` con la media y el máximo calculados aparte desde `get_recent`; la última ventana se guarda al cerrar y en < 1 s; la segunda instancia no escribe, toma el relevo y sobrevive a un cierre forzado; ningún aviso en el log. Después añade dos días de ventanas sintéticas con la app cerrada: al arrancar se pone al día, y los minutos y horas de CPU coinciden con los calculados en el script, y cada nivel empieza donde dice su plazo sin que falte nada más. Tarda ~1,5 min | Embebido |
| `scripts/verify-history.mjs <exe> <puerto> [--screenshots <carpeta>]` | Arranca la app él mismo con `SYSTEMPULSE_DATA_DIR` en una carpeta temporal y 31 días sintéticos con huecos. **Por IPC:** los cuatro rangos, en total y por dispositivo, punto a punto frente a SQL escrito aparte; < 200 ms; un rango desconocido se rechaza; 120 consultas seguidas no acumulan memoria. **En la vista:** las cifras de los cuatro rangos y de un dispositivo; un hueco no pinta ningún píxel; zoom de los cuatro gráficos con botones y con Ctrl + rueda, y la rueda sola desplaza la página; nada se recorta a 960 × 600. Sin avisos en el log ni errores de consola. Dura ~50 s | Build embebido |
| `scripts/verify-pause.mjs <puerto> [--seconds N]` | Con la vista Procesos abierta, minimiza la ventana con `ShowWindow` durante N s (30 por defecto) y la restaura. En el log del backend, una pausa y una reanudación con el mismo `sent` (0 mensajes IPC), separadas por ≥ N s; la página no recibe nada (`data-received`) pero `get_recent` trae muestras nuevas; los streams no se reabren; al volver hay datos, la lista de procesos se actualiza y la mayor separación entre muestras (`data-max-gap-ms`) es ≤ 2,1 s. Lanza PowerShell con `windowsHide`: una consola visible, al cerrarse, devolvía el foco a la ventana y la **restauraba** | Build embebido |
| `scripts/open-view.mjs <puerto> <ruta>` | Abre una vista por CDP; lo usa `measure-consumption.ps1 -View` | — |
| `scripts/measure-consumption.ps1` | Consumo de CPU y RAM del backend y de WebView2 por separado (ver «Mediciones de consumo») | Build de release |
| `scripts/measure-stability.ps1 [-Minutes N] [-View ruta] [-Csv archivo]` | Estabilidad en horas: una muestra por minuto de memoria (working set y privada), handles, hilos y CPU del backend y de WebView2, con la vista abierta (Procesos por defecto) y la ventana encima. Analiza desde el minuto 10 la pendiente por hora (mínimos cuadrados) y exige: privada del backend < 2 MB/h, handles < 20/h, hilos < 1/h y privada de WebView2 < 10 MB/h; además, que llegue al final y cierre en orden. Se niega a medir con otra instancia abierta o con batería, y la tanda no vale si hubo muestras con batería o más de un 5 % con la ventana tapada (código 4) | Build de release |
| `scripts/check-csp.mjs <puerto>` | Tauri envía la cabecera CSP; un `<script>` en línea queda bloqueado; `style-src` no lleva nonce ni hash (si no, los estilos de los componentes quedan bloqueados); Angular carga | **Solo con el build embebido** (en dev la CSP no se aplica) |
| `scripts/verify-styleguide.mjs <puerto> [--screenshots <carpeta>]` | La página `/dev/styleguide` cambia de tema con sus botones (`data-theme`, tokens y tema de la ventana nativa); «sistema» sigue a Windows; no hay peticiones fuera de la app ni errores de consola; los gráficos tienen píxeles pintados y la tabla de 500 filas solo crea las visibles; capturas PNG opcionales | `tauri dev`, o build embebido con la configuración de desarrollo de Angular para probarla **con la CSP**: `npm run tauri build -- --debug --no-bundle --config <archivo>`, con `{"build":{"beforeBuildCommand":"npm run build -- --configuration development"}}` en el archivo (en producción la página no existe) |
| `scripts/verify-shell.mjs <puerto> [--screenshots <carpeta>]` | Las 11 secciones están en la barra y cada una abre su vista (`aria-current` y título); 3 «Próximamente»; `Ctrl+1…8` navega con eventos de teclado reales (`Input.dispatchKeyEvent`), así que WebView2 no se queda los atajos; con 960 × 600 emulado la barra se pliega y no hay desbordamiento horizontal; sin peticiones externas ni errores de consola | `tauri dev` y build embebido |
| `npm run check:contrast` (`scripts/check-contrast.mjs`) | Contraste WCAG ≥ 4,5:1 de cada color de texto sobre cada fondo, en ambos temas, leído de `src/styles/_tokens.scss` | Sin la app; también en el CI |

### Procedimiento

```powershell
# 1. Build con el frontend embebido (sin instalador)
npm run tauri build -- --debug --no-bundle

# 2. Arrancar la app con el puerto de depuración abierto
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
$app = Start-Process -FilePath target\debug\systempulse.exe -PassThru

# 3. Verificar
node scripts/check-csp.mjs 9222
node scripts/verify-stream.mjs 9222 --reloads 3
(Get-Process -Id $app.Id).Threads.Count   # debe mantenerse estable entre recargas

# 4. Cerrar de forma ordenada (como el botón de cerrar), para que se escriba el
#    último log. Stop-Process mata el proceso sin pasar por RunEvent::Exit.
$app.CloseMainWindow(); $app.WaitForExit(10000)

# 5. Revisar el log: "SystemPulse starting", un "stream abierto" y un "streams cerrados"
#    por recarga, "telemetría detenida en orden" y "SystemPulse exiting"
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
| 2026-12-25 | 4.7 | Build embebido: `verify-storage-settings.mjs` correcto en 3 ejecuciones seguidas; la retención reducida se aplicó en ~1 s. **Sin explicar:** en la primera ejecución, los ajustes guardados no coincidían con los pulsados (el script aún no mostraba el archivo). No se repitió ni en esas 3 ni en 25 rondas rápidas de los mismos clics. Una pulsación ajena en la ventana lo explicaría, sin confirmar. Después, `verify-history.mjs` correcto. `verify-settings-view.mjs` falló: borraba `settings.json` para partir de cero y, en la copia privada de la carpeta que usa el entorno de desarrollo, reaparecía el archivo real del usuario. Los dos scripts de ajustes usan ahora una carpeta temporal |
| 2026-12-25 | 4.6 | Build embebido: `verify-history.mjs` correcto; `verify-shell.mjs`, `verify-stream.mjs` y `check-csp.mjs`, también. **Hallazgo de la primera ejecución:** la página no se desplazaba con la rueda sobre un gráfico, porque ECharts anula el evento siempre que hay `dataZoom`; corregido y con prueba |
| 2026-12-25 | 4.5 | Build embebido: `verify-history.mjs` correcto. 0 diferencias en los cuatro rangos; por IPC, 45 ms como mucho. **Hallazgo:** 30 días con el archivo fuera de la caché de Windows tardaba 188 ms (peor caso, 358); con la lectura anticipada, 65 (89). Tras reiniciar el equipo, 102 ms (`history_probe --only-read`, una medición) |
| 2026-12-25 | 4.4 | Build embebido: `verify-store.mjs` correcto. Con datos de 2 días, 40 días y 400 días, los tres niveles quedan a menos de 40 minutos de su plazo (el corte baja a la hora completa y los datos tienen huecos); las filas crudas, 3.084 minutos y 1.896 horas que debían quedarse siguen ahí con sus valores. Agregar y borrar tardó 31 s (dos lotes). Sin avisos |
| 2026-12-25 | 4.3 | Build embebido: `verify-store.mjs` correcto. Tras añadir 30.609 ventanas sintéticas de dos días, la app se puso al día en 31 s (dos lotes); 2.796 minutos y 49 horas sin diferencias con el cálculo del script. Vaciado final en 14 ms, sin avisos |
| 2026-12-24 | 4.2 | Build embebido: `verify-store.mjs` correcto. 5 ventanas idénticas al cálculo independiente, vaciado final en 6 ms, relevo de la segunda instancia y base íntegra tras matarla. **Hallazgo de la primera ejecución:** el relevo avisaba de 4 conflictos que eran normales (ventanas que ya había guardado la otra instancia); corregido y con prueba |
| 2026-12-13 | 1.4 | `tauri dev` y build embebido: Angular renderiza, sin errores; RSS del proceso Rust ~30 MB. CSP activa (inline bloqueado) |
| 2026-12-13 | 1.8 | Build embebido: se crea `systempulse.2026-12-13.log` al arrancar; registra arranque, `ping`, relevo de heartbeat tras recargar (`generation=1` se detiene al arrancar la 2) y `exiting` al cerrar con `CloseMainWindow` (salida con código 0) |
| 2026-12-14 | 3.1 | `tauri dev` con CDP: `verify-styleguide.mjs` correcto: claro y oscuro cambian `data-theme`, los tokens y el tema de la ventana (barra nativa); «sistema» sigue a Windows (oscuro en este equipo); 0 peticiones fuera de la app; sin errores de consola; capturas de ambos temas revisadas. `check:contrast`: 51 pares por tema ≥ 4,5:1 (peor: disco sobre seleccionado, 4,55:1; no disponible sobre seleccionado en oscuro, 4,53:1). Build embebido: el *critical CSS* de Angular añadía un nonce a `style-src` y bloqueaba los estilos de los componentes (1 error de CSP en consola); tras desactivarlo, `check-csp.mjs` (con la comprobación nueva de `style-src`) y `verify-stream.mjs --reloads 2` correctos, sin errores |
| 2026-12-15 | 3.3 | Build embebido (debug) con CDP: `check-csp` y `verify-shell` correctos; `verify-stream.mjs --reloads 2` correcto: 3 snapshots en 3 s, historial precargado tras cada recarga (24 muestras con 5 recibidas), 301 procesos en la vista Procesos y 0 streams de procesos abiertos al salir. Apagado ordenado, código 0 |
| 2026-12-15 | 3.4 | Build embebido con Angular en desarrollo y CDP: `check-csp.mjs` y `verify-styleguide.mjs` correctos (2 gráficos de ECharts pintados con la CSP, 13–16 filas creadas de 500, última fila visible al llegar al final, 0 peticiones externas, sin errores de consola). Build embebido normal: `check-csp.mjs`, `verify-shell.mjs` y `verify-stream.mjs --reloads 2` correctos. Peso del build de producción: el chunk con ECharts, la CDK y la página de muestra, 559 kB (161 kB estimados comprimido), de carga diferida; el inicial pasa de 272 a 296 kB |
| 2026-12-15 | 3.5 | Build embebido con CDP: `verify-overview.mjs` correcto (las cuatro tarjetas coinciden con `get_recent` en 5 de 5 lecturas; nada se recorta a 1280 × 800 ni a 960 × 600; sin errores de consola); `check-csp.mjs`, `verify-shell.mjs` y `verify-stream.mjs --reloads 2` correctos |
| 2026-12-17 | 3.6 (CPU y Memoria) | Build embebido con CDP: `verify-cpu-memory.mjs` correcto en 5 de 5 ejecuciones (uso de CPU frente a PDH a ≤ 0,7 puntos de media; velocidad 1,37 frente a 1,366 GHz; memoria frente a PDH y WMI a ≤ 124 MB; 12 procesadores lógicos, 4 P y 8 E, como `Win32_Processor`); `check-csp.mjs`, `verify-shell.mjs`, `verify-overview.mjs` y `verify-stream.mjs --reloads 2` correctos. La primera versión del script comparaba segundos distintos (la app medía mientras arrancaba PowerShell: 7,0 frente a 3,8 %) y leía el backend antes que el DOM (una carrera): corregidos |
| 2026-12-17 | 3.6 (Almacenamiento y Red) | Build embebido con CDP: `verify-storage-network.mjs` correcto en 7 de 7 ejecuciones con la versión final del script (escritura de 512 MB: 46,8 y 47,7 MB/s en pantalla frente a 46,0 y 42,9 en PDH en las dos con cifras guardadas; bajada y subida a 1–3 % de PDH). En todas las ejecuciones, también las de versiones anteriores, la capacidad quedó a ≤ 42 MB de WMI y los totales de red a ≤ 33 MB de `Get-NetAdapterStatistics`. La primera versión comparaba sumas con distinto número de muestras y medía la red con `Get-NetAdapterStatistics`, que se actualiza a saltos (21 % de diferencia): corregido. `verify-stream.mjs` dejaba la página sin stream para los scripts siguientes: ahora recarga al terminar. `check-csp.mjs`, `verify-shell.mjs`, `verify-overview.mjs` y `verify-cpu-memory.mjs` correctos. `verify-removable.mjs` con un pendrive real de 58,6 GB (FAT32): aparece como D: «Extraíble», capacidad a 22 MB y libre a 42 MB de WMI, se puede elegir y al quitarlo la vista vuelve a C: sin recargar ni cambiar de stream |
| 2026-12-17 | 3.7 | Build embebido con CDP: `verify-processes.mjs` correcto en 7 de 8 ejecuciones con 510–526 procesos (los mismos que `Get-Process`, ±2): 28 filas en el DOM, scroll a 60 fps con 0 fotogramas lentos y percentil 95 de 16,9 ms; búsqueda y orden en 10–16 ms (un fotograma); memoria de la app a ≤ 0,7 MB de PDH; ruta, usuario, padre e inicio iguales a Windows; System «Parcial» sin error. La ejecución fallida empezó mientras se cerraban los procesos auxiliares de la anterior: el script ahora espera a que terminen. Una versión anterior contaba fotogramas del bucle de la medición previa (120 fps falsos): corregido. `verify-stream.mjs` (lee el stream de Procesos de los atributos `data-*` del host) y los demás scripts, correctos |
| 2026-12-18 | 3.8 | Antes de diseñar: con la ventana minimizada u oculta (`ShowWindow`), `document.visibilityState` sigue en `visible` y no llega `visibilitychange`; por eso la pausa va en el backend. Build embebido con CDP: `verify-pause.mjs` correcto en 3 de 3 ejecuciones tras corregir el script: pausa de 32,6–32,7 s con `sent` igual al pausar y al reanudar (0 mensajes), la página no recibió nada, el sampler siguió, streams con el mismo id, mayor separación entre muestras 1014–1016 ms, procesos de nuevo al volver. Fallos del script antes de eso: leía `MainWindowHandle` después de minimizar (pasa a ser otra ventana del proceso) y restauraba otra; y la consola visible de PowerShell restauraba la ventana al cerrarse. Los demás scripts (`verify-stream`, `check-csp`, `verify-shell`, `verify-overview`, `verify-cpu-memory`, `verify-storage-network`, `verify-processes`), correctos en la misma sesión |
| 2026-12-18 | 3.12 | Build embebido: `verify-settings.mjs` correcto a la primera: en caliente, separaciones de 1993–2010 ms con 2 s y el mismo stream; 400 ms rechazado con «el intervalo de 400 ms está fuera del rango permitido (500–5000 ms)», archivo e intervalo sin cambios; tras reiniciar, `interval_ms=2000` en el log y separaciones de 1996–2001 ms; de vuelta a 1 s, 998–1002 ms; archivo corrupto → valores por defecto, `WARN` en el log y archivo intacto; tres cierres ordenados. El `settings.json` del usuario (no existía) quedó como estaba. Los demás scripts de ventana real, correctos en la misma sesión |
| 2026-12-18 | 3.9 | Build embebido: `verify-settings-view.mjs` correcto (24 de 24 comprobaciones) tras dos fallos del propio script: medía el minigráfico por número de puntos con solo 2 muestras al arrancar, y leía `get_recent` antes de la primera muestra; ahora mide la separación entre puntos (60 muestras de ancho a 1 s y 30 a 2 s) y espera dos muestras. Memoria 15,7 GB binarios → 16,9 GB decimales, red de Kbps a KB/s, separaciones de 1991–2008 ms con el mismo stream, y tras reiniciar todo aplicado. El `settings.json` del usuario (no existía) quedó como estaba. En la misma sesión, `verify-stream`, `check-csp`, `verify-shell`, `verify-cpu-memory`, `verify-storage-network`, `verify-processes`, `verify-pause` y `verify-settings`, correctos; `verify-overview` falló 1 de 5 lecturas en la tanda (el DOM ya tenía un snapshot más nuevo que los dos que el script acababa de pedir: carrera del script, que lee el backend antes que el DOM) y pasó 3 de 3 ejecuciones sueltas. Vitest: una prueba de `shell.spec.ts` falló una vez justo después de `cargo test`, con el equipo cargado; después, 5 de 5 sueltas y 4 de 4 tandas completas |
| 2026-12-18 | Antes de la Fase 4 (pruebas intermitentes) | Tres fallos intermitentes corregidos. **`verify-overview.mjs`:** leía `get_recent` antes que el DOM; ahora lee el DOM primero y acepta cualquiera de los tres últimos snapshots (las cuatro tarjetas del mismo): 5 de 5 ejecuciones seguidas correctas en el build de release (25 lecturas). **`shell.spec.ts`:** «Ctrl+1…7» tardaba 4,6 s de un límite de 5 porque pagaba la primera importación de las vistas diferidas; un `beforeAll` las importa (margen de 30 s) y la prueba baja a < 0,5 s; la más lenta de las 116 tarda 1,1 s. **`pdh_and_system_times_agree`:** nuevo criterio (ver «Respaldo del uso de CPU»), 6 de 6 correctas **enchufado**; con batería queda por confirmar |
| 2026-12-14 | 3.2 | Build embebido (debug) con CDP: `check-csp` correcto; `verify-shell.mjs` correcto: las 11 secciones abren su vista, 4 «Próximamente», `Ctrl+1…7` navega con teclado real, con 960 × 600 la barra mide 60 px y no hay desbordamiento; 0 peticiones externas ni errores de consola. **Hallazgo:** al volver a la vista general se abría otro stream sin cerrar el anterior (el log mostró 3 abiertos a la vez); corregido con una sola suscripción, y `verify-stream.mjs --reloads 2` tras `verify-shell` deja un stream por página. Salida con código 0 |
| 2026-12-14 | 3.11 | Build embebido con CDP: CSP activa (inline bloqueado); `verify-stream.mjs --reloads 3` correcto: 3 snapshots en 3 s en cada página, ids 1→4, cada stream anterior ya cerrado tras recargar, el actual se cierra una vez; 26 hilos antes y después de las recargas; sin errores de consola. Log: un `stream abierto` y un `streams cerrados count=1` por recarga; al cerrar con `CloseMainWindow`, `sampler detenido`, `hilo de reparto de snapshots detenido`, `telemetría detenida en orden streams=0 cycles=20 failed=0` y `SystemPulse exiting` (código 0) |
| 2026-12-13 | 1.7 | `ping` OK; contador +3 en 3,0 s (dev y embebido); tras 3 recargas, hilos estables (12 en dev). Antes de la corrección: +1 hilo por recarga |

## Comparación con el Administrador de tareas

Cada recolector (2.3–2.7) se contrasta con el Administrador de tareas (RNF-03: ±3 puntos). Los resultados valen **solo para el equipo y la versión de Windows donde se midieron**; no se generalizan.

### Herramientas

| Herramienta | Para qué |
| --- | --- |
| `cargo run -p systempulse-core --example cpu_probe -- 30 [intervalo_ms]` | Lo que mide el recolector real, una vez por segundo (o con el intervalo dado): uso con su fuente (`pdh` o `respaldo`), velocidad nominal, efectiva (estimada) y uso por núcleo. Al final, cuántas muestras salieron de cada fuente y cuántas sin valor |
| `scripts/cpu-load.ps1` | Carga estable: un proceso con N hilos en bucle en una ventana **visible**, que termina sola. Los `Start-Job` corren en procesos ocultos que Windows rebaja: su carga se caía a los ~28 s |
| `scripts/cpu-compare.ps1` | Todos los contadores candidatos de la misma muestra PDH, con contador `[ss/total s]`, fase de estabilización, avisos visuales y sonoros para las capturas, y CSV |
| `cargo run -p systempulse-core --example memory_probe -- 5` | Lo que mide el recolector de memoria; con `--raw`, una línea `clave=bytes` para scripts |
| `scripts/memory-compare.ps1` | Comparación **automática** de la memoria con PDH y WMI, con tolerancias; sale con código 1 si alguna se supera |
| `cargo run -p systempulse-core --example disk_probe -- 10` | Lo que mide el recolector de discos; con `--raw`, una línea `clave=valor` por volumen con la hora Unix en ms |
| `scripts/disk-compare.ps1` | Comparación **automática** de los discos con PDH y WMI durante una escritura de 1 GB en `%TEMP%` (que borra al terminar); sale con código 1 si algo supera su tolerancia |
| `cargo run -p systempulse-core --example network_probe -- 10` | Lo que mide el recolector de red (en Kbps, como el Administrador de tareas); con `--raw`, una línea `clave=valor` por interfaz |
| `scripts/network-compare.ps1` | Comparación **automática** de la red con `Get-NetAdapter`, `Get-NetAdapterStatistics` y PDH, con tráfico de prueba (pings grandes al router, sin salir de la red local); sale con código 1 si algo supera su tolerancia |
| `cargo run -p systempulse-core --example process_probe -- 5` | Los 8 procesos con más CPU y la suma de todos frente al total de PDH; con `--raw`, líneas `clave=valor`; con `--detail`, cuántos detalles llegan incompletos |
| `scripts/process-compare.ps1` | Comparación **automática** de los procesos con `Get-Process` y PDH `Process V2`, con un hilo de carga en un proceso aparte; sale con código 1 si algo supera su tolerancia |
| `cargo run --release -p systempulse-core --example sampler_probe -- 600` | Sampler real a 1 Hz durante N segundos: contadores cada minuto y veredicto del criterio de la 2.8 (código 1 si el retraso supera 50 ms o salta plazos) |
| `cargo bench -p systempulse-core --bench cycle` | Benchmark (criterion) de un ciclo con y sin procesos y de cada recolector (tarea 2.10). Ver «Benchmark de un ciclo» |
| `cargo run --release -p systempulse-core --example history_probe -- <carpeta>` | Tiempo de cada rango del historial con toda la retención llena, con el archivo dentro y fuera de la caché de Windows. Con `--only-read`, una sola pasada, para medir tras reiniciar |
| `cargo run --release -p systempulse-core --example disk_watch -- 900` | Vigila la lista de volúmenes con el sampler real y avisa cuando uno aparece o desaparece; termina al ver el ciclo completo (código 1 si no lo ve o hay fallos). Prueba del pendrive USB |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\locale-check.ps1` | Prueba de PDH con Windows en otro idioma (R9): idioma activo, nombres localizados, `cargo test` del núcleo, `cpu_probe` y `sampler_probe` |

### Procedimiento (CPU)

Con el Administrador de tareas abierto en Rendimiento → CPU:

```powershell
# 1. Carga de 12 hilos durante 150 s (se cierra sola)
$load = Start-Process powershell -PassThru -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"$PWD\scripts\cpu-load.ps1",'-Threads','12','-Seconds','150'
# 2. Registro de 120 s: 25 s de estabilización y avisos en los segundos 30, 45, 60, 75 y 90
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\cpu-compare.ps1 -Seconds 120 -OutFile "$env:TEMP\cpu-compare.csv"
# 3. Asegurarse de que la carga terminó
if (-not $load.HasExited) { Stop-Process -Id $load.Id }
# 4. Reposo
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\cpu-compare.ps1 -Seconds 20 -Warmup 0 -CaptureAt 10,15
```

En cada aviso, una captura con el Administrador de tareas y la terminal visibles. Para emparejar, se usa la **última línea** de la terminal en la captura y la anterior. **El Administrador de tareas muestra el valor del segundo anterior:** con un desfase de 1 s el error de `% Processor Time` baja de 3,4 a 1,3 puntos de media.

**Limitación:** la comparación no se puede automatizar con Computer Use. El Administrador de tareas corre con permisos elevados y Windows impide capturar su ventana desde una app normal.

### Resultados

Equipo: i7-1255U (4 hilos P + 8 E), Windows 11 Home 26300 (en-US), enchufado.

| Fecha | Tarea | Situación | SystemPulse | Administrador de tareas | Resultado |
| --- | --- | --- | --- | --- | --- |
| 2026-12-13 | 2.3 | Datos fijos | i7-1255U, 10 físicos, 12 lógicos, base 1700 MHz (P 1700 / E 1200) | i7-1255U, 10 núcleos, 12 procesadores lógicos, base 1,70 GHz | ✅ Coinciden |
| 2026-12-13 | 2.3 | Carga breve (1.ª versión, sin sincronizar) | Uso 41,2 %, velocidad 2221 MHz | Uso 43 %, velocidad 1,37 GHz | Velocidad ❌ ~25 % alta (base mayor). Corregido |
| 2026-12-13 | 2.3 | Reposo (2.ª versión, 2 capturas) | Uso 3,7 % / 3,5 %; velocidad 1333 / 1363 MHz | Uso 4 % / 3 %; velocidad 1,35 GHz | Coincidían por casualidad: en reposo los candidatos casi no difieren |
| 2026-12-13 | 2.3 | Carga con `Start-Job` (2 capturas) | Uso 74,2 % / 73,9 %; velocidad 1052 / 1044 MHz | Uso 93 % / 87 %; velocidad 1,37 GHz | No concluyente: la carga fluctuaba |
| 2026-12-13 | 2.3 | **Comparación sincronizada** (5 capturas con carga, 2 en reposo) | Ver tabla siguiente | | ✅ `% Processor Time` y frecuencia nominal |

Comparación sincronizada (segundo anterior a la captura, que es el que muestra el Administrador de tareas):

| Captura | Seg. | Adm. tareas: uso | `% Processor Utility` | `% Processor Time` | Adm. tareas: velocidad | Efectiva (estimada) | Nominal |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Carga 1 | 31 | 58 % | 53 | 60,4 | 1,37 GHz | 1178 | 1366 |
| Carga 2 | 45 | 61 % | 50 | 60,0 | 1,37 GHz | 1120 | 1366 |
| Carga 3 | 61 | 59 % | 41 | 58,0 | 1,37 GHz | 972 | 1366 |
| Carga 4 | 77 | 57 % | 40 | 56,1 | 1,37 GHz | 960 | 1366 |
| Carga 5 | 91 | 64 % | 57 | 62,9 | 1,37 GHz | 1228 | 1366 |
| Reposo 1 | 11 | 10 % | 8 | 12,6 | 1,37 GHz | 1039 | 1366 |
| Reposo 2 | 19 | 22 % | 28 | 21,8 | 1,35 GHz | 1466 | 1366 |

| Candidato | Error medio | Error máximo | Dentro de ±3 puntos |
| --- | --- | --- | --- |
| `% Processor Time` | 1,3 puntos | 2,6 puntos | 7/7 |
| `% Processor Utility` | 9,4 puntos | 18 puntos | 1/7 |
| Frecuencia nominal | 0,4 % | 1,2 % | — |
| Frecuencia efectiva (estimada) | 19 % | 30 % | — (no pretende coincidir) |

**Conclusión (aplicada en la 2.3):** el uso pasa a `% Processor Time` y se conservan las dos frecuencias: la nominal, como la «Velocidad» del Administrador de tareas, y la efectiva estimada, como indicio de turbo y throttling. Durante la carga la estimada fue de media 1282 MHz, por debajo de la base, por el límite de potencia del portátil. La nominal no lo refleja.

**Pendiente de validar:** el uso por procesador lógico frente a la vista «Procesadores lógicos», y la frecuencia efectiva frente a una herramienta externa (HWiNFO o similar, no instalada).
### Memoria (tarea 2.4): comparación automática

Sin intervención manual: el script lee el recolector (`memory_probe --raw`) y, justo después, fuentes independientes del sistema, que son las mismas cantidades que muestra el Administrador de tareas.

```powershell
cargo build -p systempulse-core --example memory_probe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\memory-compare.ps1 -Rounds 10
```

Resultado del 2026-12-13 (i7-1255U, 16 GB, Windows 11 Home 26300; 10 rondas, todas dentro de tolerancia):

| Métrica | Referencia | Tolerancia | Diferencia máxima |
| --- | --- | --- | --- |
| Total | WMI `Win32_ComputerSystem.TotalPhysicalMemory` | 1 MB | 0 |
| Disponible | PDH `\Memory\Available Bytes` | 256 MB | 46,3 MB |
| Comprometida | PDH `\Memory\Committed Bytes` | 256 MB | 46,3 MB |
| Límite de commit | PDH `\Memory\Commit Limit` | 1 MB | 0 |
| Paginación usada | WMI `Win32_PageFileUsage.CurrentUsage` | 64 MB | 0,4 MB |
| Paginación, tamaño | WMI `Win32_PageFileUsage.AllocatedBaseSize` | 1 MB | 0 |
| Usada frente a «En uso» (sin la lista modificada) | Calculada | Informativa | 88 MB |

- Las diferencias de disponible y comprometida cambian de signo entre rondas: es actividad real del sistema entre dos lecturas separadas por milisegundos, no un sesgo.
- La primera versión del script daba ~150 MB en la primera ronda: la primera llamada a `Get-Counter` y a CIM carga módulos entre las dos lecturas. El script hace ahora un calentamiento.
- La diferencia con «En uso» es la lista modificada más ese ruido (ver `docs/REQUIREMENTS.md`).
- **Hallazgo:** el *swap* de sysinfo daba 1,54 GB usados de paginación frente a 0,11 GB reales. Por eso el recolector no lo usa.
### Discos (tarea 2.5): comparación automática

Sin intervención manual. El script lanza el probe en segundo plano, escribe 1 GB en `%TEMP%` con `WriteThrough` (para que llegue al disco), lee PDH en la misma ventana, borra el archivo y compara.

```powershell
cargo build -p systempulse-core --example disk_probe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\disk-compare.ps1
```

Resultado del 2026-12-13 (SSD NVMe de 512 GB, volumen C:, Windows 11 Home 26300):

| Comprobación | Tolerancia | Resultado |
| --- | --- | --- |
| La escritura aparece en el volumen de `%TEMP%` | ≥ 80 % de 1024 MB | 1033 MB ✅ |
| Total escrito frente a PDH `LogicalDisk(C:)` | 10 % | 1033 frente a 1012 MB (2,1 %) ✅ |
| Otros volúmenes no reciben la escritura | < 10 % | Solo hay C: ✅ |
| Capacidad frente a WMI `Win32_LogicalDisk.Size` | Exacta | Idéntica ✅ |
| Libre frente a WMI `Win32_LogicalDisk.FreeSpace` | 256 MB | 0,1 MB ✅ |

- Antes de implementar, una medición segundo a segundo de `IOCTL_DISK_PERFORMANCE` sobre `C:` frente a PDH `LogicalDisk(C:)` y `PhysicalDisk(_Total)` dio < 1 % en cada segundo, **sin permisos de administrador**.
- La comparación usa el **total de toda la ventana** y no segundo a segundo: una escritura de 1 GB cae en uno o dos segundos, y un desfase de 1 s entre las dos fuentes la perdía (la primera versión del script daba 756 frente a 1024 MB por eso).
- La capacidad se compara con una lectura nueva tomada después de borrar el archivo; si no, el libre difería en el GB borrado.
- Trampa de PowerShell que se repitió: una variable `$probe` pisaba el parámetro `[string]$Probe` (no distingue mayúsculas) y convertía el proceso en texto.
- **Fallo intermitente de `cpu_collector_reads_real_metrics` (2026-12-13, durante la 2.5):** una vez, con la CPU en reposo, un núcleo salió como `None` en una muestra (PDH marcó su valor como no válido de forma transitoria; el recolector lo da como `null`, según la convención). No se reprodujo en 65 ejecuciones más. La prueba exigía un valor en cada núcleo en **una** muestra; ahora exige un valor válido de cada núcleo en al menos una de **tres** muestras seguidas, y el mensaje de fallo muestra todas. Al medir la frecuencia de fallos: contar por **código de salida** del binario de pruebas, no buscando el texto «FAILED» (eso dio un falso 15 de 15). Los binarios de las pruebas de integración están en `target\debug\build\systempulse-core\<hash>\out\`. Explicado el 2026-12-14: ver «Hallazgo: uso de CPU no válido con batería».
### Red (tarea 2.6): comparación automática

Sin intervención manual y sin descargar nada: el tráfico de prueba son pings de 65 000 bytes al router de la ruta por defecto, en 8 procesos a la vez. No sale de la red local.

```powershell
cargo build -p systempulse-core --example network_probe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\network-compare.ps1
```

Resultado del 2026-12-13 (Wi-Fi Realtek RTL8852BE, Windows 11 Home 26300):

| Comprobación | Tolerancia | Resultado |
| --- | --- | --- |
| Interfaces listadas = `HardwareInterface` y `Up` según `Get-NetAdapter` | Iguales | 1 de 15 adaptadores ✅ |
| Totales frente a `Get-NetAdapterStatistics` | 1 MB | 0 KB ✅ |
| Recepción en la interfaz activa | ≥ 80 % de las respuestas (186 de 200, ~11,5 MB) | 14,4 MB ✅ |
| Envío en la interfaz activa | Ídem | 12,9 MB ✅ |
| Recibido en la ventana frente a PDH `Network Interface` | 10 % | 2,1 % ✅ |
| Enviado en la ventana frente a PDH | 10 % | 1,7 % ✅ |

- **El router limita el ICMP** (~0,4 MB/s por sentido): con pings en serie, la primera versión del script solo movió 0,9 MB en 13 s y el ruido de fondo distorsionaba la comparación. Ahora usa 8 procesos durante 40 s y calcula lo esperado a partir de las respuestas reales.
- La comparación con PDH usa solo las muestras del probe cuyo intervalo cae dentro de la ventana de PDH.
- Los pings en curso al terminar se detienen por PID; los archivos temporales se borran.
### Procesos (tarea 2.7): comparación automática

Sin intervención manual. La carga es un PowerShell que ocupa un hilo ~25 s (se detiene por PID).

```powershell
cargo build -p systempulse-core --example process_probe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\process-compare.ps1
```

Resultado del 2026-12-13 (i7-1255U, 12 procesadores lógicos, Windows 11 Home 26300), dos ejecuciones:

| Comprobación | Tolerancia | Resultado |
| --- | --- | --- |
| Número de procesos frente a `Get-Process` | ±10 | 313/311 y 300/298 ✅ |
| Suma del CPU de los procesos frente al total (criterio de aceptación) | 10 puntos | Máx. 8,2 y 5,6; media 5,3 y 1,5 ✅ |
| CPU del proceso con carga frente a PDH `Process V2` ÷ 12 | 1,5 puntos | 8,46/8,29 % y 8,34/8,34 % ✅ |
| Conjunto de trabajo privado de los 15 mayores frente a PDH | 5 % o 4 MB | Peor diferencia 0,3 MB ✅ |
| Detalle de todos los procesos | Sin errores | ~300 en 1,7 s; 166 incompletos (servicios y protegidos) ✅ |

- **La memoria de los navegadores cambia en segundos.** La primera versión del script leía PDH varios segundos después del probe y daba diferencias de hasta 240 MB, y alguna muestra de PDH no válida (valor 0). Leídas una tras otra coinciden: ahora hace 3 rondas (probe y enseguida PDH), toma la menor diferencia de cada proceso y descarta las muestras con `Status` distinto de 0.
- La suma queda por debajo del total: el tiempo de interrupciones y DPC no es de ningún proceso, y el de los que terminan dentro del intervalo se pierde.
- La comparación de fuentes que llevó a `NtQuerySystemInformation` (sysinfo dejaba 173 de 310 procesos a 0) está en [REQUIREMENTS](REQUIREMENTS.md#procesos-rf-06).
### Sampler (tarea 2.8): 10 minutos a 1 Hz

Criterio de aceptación: sin retraso **acumulado** > 50 ms en 10 minutos a 1 Hz.

```powershell
cargo run --release -p systempulse-core --example sampler_probe -- 600
```

El ejemplo mide la **deriva** (retraso medio del último minuto menos el del primero) y falla si pasa de 50 ms o se salta algún plazo. La fluctuación de un ciclo aislado se informa aparte: en Windows un temporizador puede despertar hasta ~15,6 ms tarde, y el planificador, más con el equipo ocupado.

Resultados del 2026-12-13 (i7-1255U, Windows 11 Home 26300, enchufado, uso normal del equipo), build de release:

| Ejecución | Snapshots | Plazos saltados | Retraso primer / último minuto | Deriva | Fluctuación máx. | Ciclo más lento |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 600 en 600,0 s | 0 | Retraso final 14,8 ms | — | 63,0 ms | 347 ms |
| 2 | 600 en 600,0 s | 0 | 28,3 / 7,8 ms | −20,5 ms ✅ | 644,6 ms | 1.542 ms |

- **La primera ejecución** usaba un veredicto más estricto que el criterio (ningún ciclo aislado > 50 ms) y lo marcó como fallo por un despertar de 63 ms, aunque el retraso no se acumuló (último ciclo, 14,8 ms). Se corrigió el ejemplo para medir la deriva.
- **Ciclos lentos al principio de la segunda:** los tres primeros tardaron 1.542, 813 y 329 ms, con el equipo ocupado (17,8 % de CPU en el primer minuto). No se reprodujo en 5 arranques nuevos ni en otra ejecución de 15 s (ningún recolector pasó de 43 ms). Se atribuye a actividad externa. El sampler respondió como debe: no encadenó muestras, no saltó plazos y volvió a su ritmo en el cuarto ciclo. Lo único lento de verdad es **crear** el recolector de CPU (450–600 ms, inicialización de PDH), que ocurre antes del primer plazo.
- Las pruebas unitarias de temporización usan una fuente simulada con intervalos de 5–50 ms y comprueban que el retraso **no crezca**, no que sea 0. Sin fallos en 30 ejecuciones seguidas ni en 10 con el equipo al 100 % de CPU.
### Benchmark de un ciclo (tarea 2.10)

```powershell
cargo bench -p systempulse-core --bench cycle
```

`benches/cycle.rs` (criterion) mide un ciclo completo de `SystemSource` con y sin la lista de procesos, y cada recolector por separado. Mide solo la recolección, no la espera hasta el plazo. En el caso con procesos, el ciclo que crea el recolector queda fuera de la medición. El CI no lo ejecuta: en un runner compartido el tiempo es ruido.

Criterio de PHASE0 §12 (objetivo inicial): un ciclo sin procesos < 5 ms y con procesos < 30 ms.

Resultados del 2026-12-14 (i7-1255U, Windows 11 Home 26300, **con batería** al 96 %, plan Equilibrado), mediana con su intervalo de confianza del 95 %:

| Medición | Tiempo | Objetivo |
| --- | --- | --- |
| `cycle/system` (CPU + memoria + discos + red) | **1,24 ms** (1,20–1,28) | < 5 ms ✅ |
| `cycle/system+processes` | **4,82 ms** (4,68–5,03) | < 30 ms ✅ |
| `collector/cpu` | 94 µs | |
| `collector/memory` | 26 µs | |
| `collector/disks` | 132 µs | |
| `collector/network` | 842 µs | |
| `collector/processes` | 3,14 ms | |

- **Criterion repite el ciclo sin pausa**, con cachés calientes y la CPU a frecuencia alta. A 1 Hz cada ciclo arranca en frío y cuesta más: la medición del ADR 0006, una muestra por segundo, dio ~2,7 ms sin procesos y ~7,7 ms con procesos. Ambas cifras cumplen el criterio con margen, así que no hace falta ajustarlo.
- **Los procesos son ~75 % del ciclo,** y la red es lo más caro del resto (`GetIfTable2` devuelve todas las interfaces, también las virtuales que luego se filtran). Por eso los procesos solo se recolectan con suscriptores (tarea 2.9).
- **Para comparar en el futuro,** usar las mismas condiciones. Criterion guarda la última ejecución en `target/criterion` e informa del cambio respecto a ella.

### Respaldo del uso de CPU con `GetSystemTimes` (tarea 3.10)

```powershell
cargo test -p systempulse-core --lib pdh_and_system_times_agree
cargo run --release -p systempulse-core --example cpu_probe -- 300          # 300 muestras a 1 s
cargo run --release -p systempulse-core --example cpu_probe -- 300 300      # 300 muestras a 300 ms
```

**Concordancia** con ambas fuentes válidas (2026-12-14, enchufado, plan Balanced). Se tomaron 3 tandas de la prueba `pdh_and_system_times_agree`, cada una con 10 muestras de 400 ms en reposo y 10 con 6 hilos ocupados:

| Tanda | Diferencia media | Máxima |
| --- | --- | --- |
| 1 | 0,73 puntos | 2,03 |
| 2 | 0,85 puntos | 1,80 |
| 3 | 0,60 puntos | 1,41 |

**Con batería, la concordancia empeora y aparecen valores atípicos.** En 15 tandas más (mismo día, 85 %):
- Diferencia media: 0,9–1,75 puntos.
- Máxima: en la mayoría de las tandas, entre 2 y 5 puntos.
- Tres muestras sueltas se separaron mucho más: 17,5, 9,1 y 7,1 puntos.

Una primera versión de la prueba exigía media ≤ 2 y máxima ≤ 5, y falló una vez (con batería) al pasar los checks. Por eso ahora exige **mediana ≤ 2 y percentil 90 ≤ 5**: sigue fallando si las fuentes discrepan de forma sistemática, pero no por un valor atípico aislado. Con ese criterio, 0 fallos en 8 ejecuciones completas con batería. Aun así volvió a fallar una vez con batería (2026-12-18): 20 muestras, mediana 0,73, las 17 menores ≤ 1,9 y tres atípicos de 4,9, 6,0 y 10,1 puntos. Con 20 muestras el percentil 90 es el segundo valor más alto, así que bastaban dos atípicos. Desde entonces la prueba toma 30 muestras y exige **mediana ≤ 2 y al menos el 80 % a ≤ 5 puntos** (admite hasta 6 atípicos); el mensaje de fallo da las diferencias en orden de lectura, para ver si los atípicos coinciden con el cambio de carga.

**Qué no se sabe:** cuál de las dos fuentes acierta en esas muestras atípicas. Es coherente con el hallazgo de que la base de tiempo de PDH se descontrola con batería, lo que podría dar un valor de PDH «válido» pero distorsionado. Pero no se ha comprobado con una tercera fuente. Enchufado no se vio ninguno.

**Con batería** (mismo día, 85 %, plan Balanced):

| Corrida | Uso total de PDH | Del respaldo | Sin valor | Muestras con algún núcleo sin valor |
| --- | --- | --- | --- | --- |
| 300 × 1 s | 300 | 0 | **0** | 25 (8 %) |
| 300 × 300 ms | 299 | 1 | **0** | 2 |

- **Se cumple el criterio de la 3.10:** con batería, el uso total no quedó sin valor en ninguna de las 600 lecturas.
- **El respaldo actuó una vez en condiciones reales.** En ese ciclo, PDH no dio ni el total ni el uso por núcleo (la lista llegó vacía), y `GetSystemTimes` sí dio el total (8,2 %).
- **Hoy los fallos del total en PDH fueron mucho más raros** que en el hallazgo inicial (1 de 600 frente al 4–8 %). La frecuencia del fallo varía de un día a otro.
- **Los huecos por núcleo siguen ahí,** y son más frecuentes que los del total: algún núcleo sin valor en el 8 % de las muestras a 1 s. No tienen respaldo, así que la UI debe dibujarlos como huecos.
- **Enchufado, el resultado frente al Administrador de tareas no cambia por construcción:** si PDH es válido, el valor es el de PDH (`pdh_wins_and_the_fallback_only_fills_gaps`). Por eso no se repitió `cpu-compare.ps1`, que mide los contadores PDH directamente.

### Pruebas manuales del cierre de la Fase 2

#### Pendrive USB (tarea 2.5)

```powershell
cargo run --release -p systempulse-core --example disk_watch -- 900
```

Con el ejemplo en marcha, conectar el pendrive, esperar a que aparezca en el Explorador y quitarlo con «Expulsar». No escribe en ningún volumen.

Resultado del 2026-12-14 (pendrive de 62,9 GB, FAT32, etiqueta «LINUX MINT»):

| Segundo | Evento |
| --- | --- |
| 13 | Aparece `D:\`, extraíble, FAT32, 59,8 GB libres de 62,9 GB. Coincide con `Get-Volume` (62.897.750.016 bytes) |
| 14 | Ya hay tasas de E/S del volumen nuevo (empieza sin ellas, como se espera) |
| 50 | Desaparece `D:\` |

El sampler hizo 53 ciclos sin fallos ni plazos saltados; el más lento, 69 ms, mientras Windows montaba o desmontaba el volumen. ✅

Un primer intento no vio ningún volumen: el pendrive no llegó a conectarse en los 120 s de margen (Windows no registró ninguna llegada de disco USB). Por eso el ejemplo admite ahora un margen largo y termina solo al ver el ciclo completo.

#### Hallazgo: uso de CPU no válido con batería

Al pasar los checks antes del cambio de idioma, `tests/cpu.rs` falló 5 de 30 veces, siempre porque PDH no devolvía el uso total. Las pruebas no habían fallado nunca, ni en local ni en el CI. Un diagnóstico temporal, con tres consultas en paralelo y una lectura cada 300 ms durante 30 s, dio:

| Condición | `Processor Information(_Total)\% Processor Time` | `Processor(_Total)\% Processor Time` | `% Processor Utility` | `GetSystemTimes` |
| --- | --- | --- | --- | --- |
| Con batería, plan Equilibrado | 6 de 100 no válidas | 8 de 100, en los mismos instantes | 0 de 100 | Sin anomalías |
| Enchufado, plan Equilibrado | 0 de 100 | 0 de 100 | 0 de 100 | Sin anomalías |

- El código es `PDH_CALC_NEGATIVE_DENOMINATOR` (0x800007D6): la base de tiempo del contador retrocede entre dos lecturas, en todas las consultas a la vez. Es un comportamiento de Windows con batería, no de una consulta concreta.
- Además, un núcleo concreto (la CPU 3) pasó 3 s sin valor válido mientras los demás sí lo tenían.
- El recolector ya lo trataba bien (`None`, sin `Err`). Lo que estaba mal eran las pruebas, que exigían un valor en cada muestra. Ahora toleran huecos aislados, pero fallan si más del 25 % de las muestras no traen uso o si menos de la mitad de los núcleos tienen valor. Con batería, el cambio pasó de 5 fallos de 30 a 1 (un núcleo sin valor en las 6 muestras, que es lo que motivó la segunda relajación); enchufado, 0 de 20. Con batería, la versión final pasó en las dos ejecuciones completas de `cargo test -p systempulse-core` de la prueba en es-MX (más abajo).

#### PDH con Windows en es-MX (R9)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\locale-check.ps1
```

Se ejecuta con el idioma de visualización de Windows en Español (México), después de cerrar sesión y volver a entrar. Antes de cambiarlo, con Windows en inglés, el script terminó OK (la ruta en inglés de `Get-Counter` funciona y la española no).

Resultado del 2026-12-14, con Windows en `es-MX` (interfaz y formato regional) y **con batería**:

| Paso | Resultado |
| --- | --- |
| 1. Idioma | `Get-Counter` con la ruta en inglés **falla** y con la española (`\Procesador(_Total)\% de tiempo de procesador`) funciona: los nombres localizados estaban activos, así que la prueba es válida |
| 2. `cargo test -p systempulse-core` | Todas en verde en la segunda ejecución (ver la nota sobre la primera) |
| 3. `cpu_probe` (release) | 10 de 10 muestras con uso total, por núcleo, velocidad nominal y frecuencia efectiva |
| 4. `sampler_probe` 15 s | 15 snapshots en 15,0 s, 0 saltados, 0 fallidos, deriva +0,0 ms |
| Código de salida | 0 («OK: PDH funciona con este idioma de Windows») |

Conclusión: `PdhAddEnglishCounterW` resuelve las rutas en inglés con Windows en español. **R9 queda verificado en este equipo** (Windows 11 Home 26300, es-MX); otros idiomas no se han probado.

Nota sobre la primera ejecución: falló una vez `the_sampler_publishes_real_snapshots_on_schedule`, en la cota superior de tiempo (5 muestras a 500 ms en menos de 4,5 s). Los datos eran correctos. Fue justo después de iniciar sesión, con la CPU al 64 % por los programas de arranque. Repetida 8 veces seguidas, también en es-MX: 0 fallos. Se trata como un fallo puntual por carga externa y la prueba no se cambia; si se repite en el CI, habrá que revisar esa cota.

Después de la prueba, Windows volvió a `en-US` y la ruta en inglés de `Get-Counter` vuelve a funcionar.

## Mediciones de consumo

Objetivos y método: [ADR 0005](adr/0005-objetivos-de-consumo.md) (D5). Backend < 1 % de CPU y < 40 MB de working set; app completa < 3 % de CPU con la UI visible en Overview, a 1 Hz; WebView2 < 250 MB de memoria privada con la UI completa. Se **exigen** en las tareas 3.5 y 4.8; antes solo se registran.

### Procedimiento

```powershell
npm run tauri build -- --no-bundle          # build de release con el frontend embebido
powershell -ExecutionPolicy Bypass -File scripts\measure-consumption.ps1 -KeepOnTop
```

El script:
- Se niega a medir con batería (salvo con `-AllowBattery`, que no vale para registrar resultados) y anota el plan y el modo de energía.
- Hace 3 tandas: 30 s de calentamiento y 120 s de medición cada una. Da la mediana.
- Cierra la app de forma ordenada al final de cada tanda.
- Comprueba en cada muestra que la ventana esté a la vista (25 puntos). Si alguna tanda baja del 80 %, sale con código 4 y la medición no vale: el objetivo es con la UI visible. Con `-KeepOnTop`, la ventana se queda encima de las demás sin quitar el foco.
- Con `-View cpu` (u otra ruta) mide con esa vista abierta: la abre `scripts/open-view.mjs` por CDP antes del calentamiento.

**Condiciones fijas:** portátil enchufado, plan **Balanced** y modo **Equilibrado**, y sin actividad pesada en el equipo durante la medición (sin compilar ni reproducir vídeo).

**Resolución:** Windows contabiliza el tiempo de CPU de un proceso por *ticks* del reloj (~15,6 ms). Un proceso que trabaja en ráfagas de microsegundos puede acumular 0 ticks en 120 s. Un «0 %» significa «por debajo de lo que se puede medir así» (del orden de < 0,01 %), no exactamente cero.

### Resultados

| Fecha | Tarea | Build | Condiciones | Backend CPU | Backend RAM (WS / privada) | WebView2 CPU | WebView2 RAM (WS / privada) | Total CPU |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-13 | 1.10 línea base (app vacía: ventana con `ping` y heartbeat a 1 Hz) | release, 8,6 MB | Enchufado; Balanced / Equilibrado | 0 % (< 0,01 %) | 31,7 / 9,2 MB | 0,07 % | 349,7 / 142,6 MB (6 procesos) | 0,07 % |
| 2026-12-15 | 3.5 vista general con datos reales a 1 Hz (**exigida**) | release, 9,2 MB | Enchufado; Balanced / Equilibrado; ventana 100 % visible | 0,04 % | 36,9 / 13,5 MB | 0,10 % | 376,3 / 163,7 MB (6 procesos) | 0,15 % |
| 2026-12-17 | 3.6 vista CPU abierta (`-View cpu`): gráfico de ECharts y cuadrícula de 12 núcleos a 1 Hz | release, 9,2 MB | Enchufado; Balanced / Equilibrado; ventana 100 % visible | 0,03 % | 37,3 / 14,0 MB | 0,33 % | 410,9 / 185,3 MB (6 procesos) | 0,35 % |
| 2026-12-17 | 3.7 vista Procesos abierta (`-View processes`): ~310 procesos por segundo por IPC, tabla ordenada por CPU | release, 9,2 MB | Enchufado; Balanced / Equilibrado; ventana 100 % visible | 0,07 % | 38,4 / 15,5 MB | 0,22 % | 406,0 / 187,4 MB (6 procesos) | 0,29 % |
| 2026-12-24 | 4.2 vista general guardando el historial (**puerta de memoria**) | release, 11 MB | Enchufado; Balanced / Equilibrado; ventana 100 % visible | 0,03 % | **38,1** / 14,0 MB | 0,11 % | 385,3 / 166,7 MB (6 procesos) | 0,14 % |
| 2026-12-25 | 4.4 vista general con agregados y retención | release, 11,1 MB | Enchufado; Balanced / Equilibrado; ventana 100 % visible | 0,03 % | 38,1 / 13,7 MB | 0,11 % | 387,8 / 169,4 MB (6 procesos) | 0,14 % |

**Veredicto de la 3.5: los cuatro objetivos del ADR 0005 se cumplen.** Por tanda, CPU total: 0,159 %, 0,126 % y 0,146 %; working set del backend: 36,8, 36,9 y 36,9 MB.

- **El margen más justo es el working set del backend** (36,9 MB de 40). Su memoria privada es de solo 13,5 MB. En otras seis tandas del mismo día, que no cuentan para el veredicto (en tres no se comprobaba la visibilidad y en dos la ventana estuvo tapada), fue de 34,7 a 40,7 MB: una pasó de 40, sin causa identificada. Vigilarlo en la 4.8, cuando se añada SQLite.
- **WebView2** usa unos 21 MB más de memoria privada que la app vacía. Esta vista no carga ECharts: habrá que medir otra vez con las vistas de la 3.6.

**Vista CPU (3.6), dentro de los objetivos.** Por tanda, CPU total: 0,200 %, 0,371 % y 0,350 %; working set del backend: 37,1, 37,3 y 37,3 MB. Frente a la vista general, WebView2 gasta unas tres veces más CPU (0,33 % frente a 0,10 %: el canvas de ECharts se repinta cada segundo) y unos 22 MB más de memoria privada. El backend no cambia.

**Puerta de memoria de la 4.2: se cumple** (38,1 MB en las tres tandas; objetivo: 40; estimación previa: 38–39). Son 1,2 MB más que la vista general en la 3.5, medidos en días distintos, y el ejecutable crece 1,8 MB por SQLite. **Lo que esta medición no cubre:** cada tanda dura 2,5 min con una base casi vacía, sin agregados ni consultas, y en la vista general. La vista Procesos usaba 1,5 MB más en la 3.7, así que el margen real es menor. Volver a medir en la 4.3, la 4.5 y la 4.8.

**Puerta de memoria de la 4.3 y la 4.4: se cumple** (38,1 MB, igual que en la 4.2). Los agregados y la retención no añaden memoria apreciable. La medición de la 4.3 con batería (38,3 MB, una tanda) queda sustituida por esta.

**Memoria tras consultar el historial (4.5):** `verify-history.mjs`, con una base de 31 días, mide 38,6 MB antes, 39,6 tras las comprobaciones, 39,8 tras 40, 80 y 120 consultas más y **39,9 MB** (16,1 privados) tras 15 s sin uso. Es un aumento fijo de ~1,3 MB, no una fuga. **Cumple los 40 MB, pero sin margen:** la vista Procesos usaba 1,5 MB más que la general en la 3.7, y esa combinación no se ha medido. Hay que hacerlo en la 4.8.

**Memoria con la vista Historial (4.6): supera los 40 MB por poco.** Tres ejecuciones de `verify-history.mjs` con una base de 31 días (al menos la última, con batería): 38,4–38,8 MB antes de consultar, 40,0–40,2 tras 120 consultas y **40,4–40,5 MB** después de usar la vista (15,9–16,0 privados). No crece con las consultas. Se probó a reducir la caché de SQLite a 256 KB, el búfer de lectura a 64 KB y los valores del percentil a `f32`: sin mejora, así que se descartó. No es el método del ADR 0005; el resultado con ese método está debajo.

**Consumo con la vista Historial abierta (4.7, 2026-12-25): cumple los tres objetivos.** Método del ADR 0005 (enchufado, plan y modo Equilibrado, tres tandas de 120 s a la vista) con una base de 32 MB: backend **39,3 MB** de working set (39,2–39,6) y 14,6 privados, 0,04 % de CPU; app 0,13 % de CPU; WebView2 190,5 MB privados. **El margen es de 0,4–0,8 MB**, y no cubre un uso intenso: en `verify-history.mjs`, con el mismo ejecutable, llegó a 40,1 tras 120 consultas seguidas.

Valores por tanda de la línea base (CPU de WebView2): 0,072 %, 0,141 % y 0,024 %. La RAM fue estable entre tandas (±1 MB).

Lectura de la línea base:
- **Backend:** ya está por debajo del objetivo de 40 MB. Todavía no recolecta métricas, así que la Fase 2 dirá cuánto añade el sampler.
- **WebView2:** ocupa unas 11 veces más RAM que el backend (6 procesos: navegador, GPU, red, almacenamiento y renderizador). Es el riesgo R1. Su CPU en reposo es mínima, pero la interfaz actual solo actualiza un número por segundo; los gráficos de la Fase 3 serán la prueba real.
- El *working set* de WebView2 incluye páginas compartidas con otros procesos, como las DLL de Edge. La memoria privada (142,6 MB) es la parte que realmente se le atribuye.

### Estabilidad de 3 horas (antes de la Fase 4)

Medida el 2026-12-18 con `scripts\measure-stability.ps1 -Minutes 180` (build de release, vista **Procesos**, ~310 procesos por segundo por IPC, ventana encima y 100 % visible en las 180 muestras; plan Balanced). Objetivo: una línea base de fugas antes de añadir SQLite, para que la prueba de 8 h de la 4.8 tenga con qué compararse.

**Los seis criterios se cumplen**, pero el script dio la tanda por **no válida** (código 4): el portátil estuvo **con batería del minuto 67 al 137** (71 muestras). La regla de «enchufado» es para el consumo de CPU, que depende del plan de energía; para las fugas, los tramos con y sin batería dan las mismas curvas (tabla). Se registra como línea base de estabilidad, **no** como medición de consumo.

| Métrica (desde el minuto 10) | Pendiente / h | Mediana primeros 30 min → últimos 30 min | Mín – máx | Criterio |
| --- | --- | --- | --- | --- |
| Backend, memoria privada | +0,46 MB | 15,6 → 17,0 MB | 15,3 – 17,0 | < 2 MB/h ✅ |
| Backend, working set | −0,04 MB | 35,5 → 35,2 MB | 30,3 – 38,8 | — |
| Backend, handles | 0 | 338 → 338 | 338 – 338 | < 20/h ✅ |
| Backend, hilos | −0,11 | 20 → 20 | 20 – 23 | < 1/h ✅ |
| Backend, CPU | 0 | 0,08 → 0,09 % | 0,06 – 0,37 % | — |
| WebView2, memoria privada (6 procesos) | +2,45 MB | 193,6 → 200,8 MB | 183,4 – 205,1 | < 10 MB/h ✅ |
| WebView2, handles | +4,2 | 2935 → 2945 | 2930 – 2960 | — |
| WebView2, CPU | 0 | 0,12 → 0,12 % | 0,06 – 0,20 % | — |

- **La memoria privada del backend sube la primera hora y después se queda fija:** 15,25 MB en el minuto 15, 16,96 MB en el 60 y 16,96 MB en todas las lecturas cada 15 min hasta el 180. Es calentamiento (montículo y búferes que llegan a su tamaño), no una fuga. Por tramos: +1,86 MB/h en 10–66 (enchufado), +0,01 en 67–137 (batería) y −0,24 en 138–180 (enchufado).
- **WebView2** se comporta igual: +5,5 MB/h la primera hora y plano después (−2,0 y +0,9 MB/h); sus handles, +19,6/h al principio y planos después.
- **Working set del backend: 35,2 MB**, por debajo de los 40 MB del ADR 0005. Los 44,3 MB de una prueba de 3 minutos previa eran del arranque.

## Pendiente

- Comparación manual de métricas con el Administrador de tareas (criterio del MVP).
