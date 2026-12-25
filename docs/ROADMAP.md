# Roadmap de SystemPulse

Seguimiento de fases y tareas. Las dependencias y los **criterios de aceptación** de cada tarea están en [PHASE0.md §12](PHASE0.md); este documento registra el estado de cada tarea y dónde quedó hecha.

Leyenda: ✅ completada · 🔄 en curso · ⏳ pendiente

## Resumen

| Fase | Versión | Estado |
| --- | --- | --- |
| 0 — Investigación y planificación | — | ✅ Entregada; D1–D4 y D10 resueltas |
| 1 — Configuración del entorno | MVP | ✅ 10 de 10 tareas |
| 2 — Motor de recopilación | MVP | ✅ 10 de 10 tareas; cerrada el 2026-12-14 tras las pruebas manuales ([PR #17](https://github.com/Junix1717/systempulse/pull/17), `889467e`) |
| 3 — Interfaz y tiempo real | MVP | ✅ 12 de 12 tareas (PRs #19–#31). Plan aprobado el 2026-12-14 ([PHASE3.md](PHASE3.md), [ADR 0007](adr/0007-interfaz-fase-3.md); [PR #18](https://github.com/Junix1717/systempulse/pull/18), `3d8f824`). Línea base de estabilidad y pruebas intermitentes: [PR #32](https://github.com/Junix1717/systempulse/pull/32), `cf43fee` |
| 4 — Persistencia e historial | MVP (v0.1.0) | 🔄 Plan aprobado el 2026-12-24 ([PHASE4.md](PHASE4.md), [ADR 0008](adr/0008-persistencia-fase-4.md); [PR #33](https://github.com/Junix1717/systempulse/pull/33), `30a1745`). 4 de 8 tareas |
| 5a — Alertas y exportación | v0.2 | ⏳ |
| 5b — GPU | v0.3 | ⏳ |
| 5c — Anomalías y diagnósticos | v0.4 | ⏳ |
| 6 — Optimización y calidad | v1.0 | ⏳ |
| 7 — Distribución | v1.0 | ⏳ |

Alcance del MVP: [ADR 0003](adr/0003-alcance-mvp.md).

## Fase 1 — Configuración del entorno

| ID | Tarea | Estado | Referencia |
| --- | --- | --- | --- |
| 1.1 | Verificar toolchain | ✅ | `docs/setup-check.ps1` · `f2a4e86` |
| 1.2 | Git y repositorio en GitHub, `.gitignore`, `.editorconfig`, licencia | ✅ | `11eeba2`, `559f69e` · [ADR 0004](adr/0004-licencia-y-repo-publico.md) |
| 1.3 | Workspace de Cargo + `systempulse-core` vacío | ✅ | `fac7dcd` · [ADR 0001](adr/0001-workspace-core-separado.md) |
| 1.4 | Proyecto Angular + app Tauri 2 | ✅ | `774f19f` |
| 1.5 | Herramientas de calidad | ✅ | `7dbfcc8` |
| 1.6 | CI en GitHub Actions (`windows-latest`) | ✅ | [PR #1](https://github.com/Junix1717/systempulse/pull/1) · `4f319f5` |
| 1.7 | Comando `ping` y `Channel` con un contador real del backend | ✅ | [PR #3](https://github.com/Junix1717/systempulse/pull/3), `7a0d0af` |
| 1.8 | Logs con `tracing` a archivo rotativo | ✅ | [PR #4](https://github.com/Junix1717/systempulse/pull/4), `8cc9eb8` |
| 1.9 | Primera versión de README, docs/\* y CHANGELOG | ✅ | [PR #5](https://github.com/Junix1717/systempulse/pull/5), `069a7ec`. Los 8 archivos existen; DATABASE es provisional hasta la 4.1 |
| 1.10 | Línea base de consumo de la app vacía | ✅ | [PR #6](https://github.com/Junix1717/systempulse/pull/6), `330d121` |

Notas de la fase:

- **1.4:** el criterio de PHASE0 dice `cargo tauri dev`; se usa `npm run tauri dev` porque el CLI de Tauri es una devDependency de npm (es el mismo CLI). El mínimo de Rust subió a 1.92, que es el que exige Tauri 2.13.
- **1.10:** D5 aprobada ([ADR 0005](adr/0005-objetivos-de-consumo.md)). Medido con `scripts/measure-consumption.ps1` (release, enchufado, Balanced). Mediana de 3 tandas: backend 0 % de CPU (bajo la resolución) y 31,7 MB; WebView2 0,07 % de CPU y 349,7 MB de working set (142,6 MB privada). Detalle en [TESTING.md](TESTING.md). Después se fijó el objetivo de RAM de WebView2: < 250 MB de memoria privada con la UI completa.
- **1.8:** archivo `%LOCALAPPDATA%\SystemPulse\logs\systempulse.AAAA-MM-DD.log` (rotación diaria por fecha **UTC**, se conservan 14), escrito desde un hilo aparte. Filtro por defecto `info` para SystemPulse (`debug` en depuración) y `warn` para dependencias; se cambia con `SYSTEMPULSE_LOG`. Los `panic` también quedan en el log. Verificado en la app real: el archivo se crea al arrancar y registra el cierre ordenado (`RunEvent::Exit` vacía el último lote).
- **1.7:** los scripts de verificación por CDP quedaron en `scripts/` (ver [TESTING.md](TESTING.md)). Verificado en la ventana real, tanto en dev como con el frontend embebido (con CSP): `ping` responde y el contador avanza 3 en 3 s. Se corrigió una fuga de hilos al recargar la página (`Channel::send` sigue devolviendo `Ok` sin receptor): ahora un contador de generación garantiza un único heartbeat activo.
- **1.6:** tres jobs en paralelo (`frontend`, `rust`, `cargo-deny`) con las actions fijadas por SHA. Desde esta tarea, los cambios entran en `main` mediante PR con el CI en verde.

## Fase 2 — Motor de recopilación

| ID | Tarea | Estado |
| --- | --- | --- |
| 2.1 | Modelos de dominio + generación de tipos TS con `ts-rs` | ✅ [PR #7](https://github.com/Junix1717/systempulse/pull/7), `a3b9021` |
| 2.2 | Trait `Collector`, `SampleContext` y errores con `thiserror` | ✅ [PR #8](https://github.com/Junix1717/systempulse/pull/8), `7a6371f` |
| 2.3 | Recolector de CPU (sysinfo) + frecuencia efectiva (PDH) | ✅ [PR #9](https://github.com/Junix1717/systempulse/pull/9), `087acae` |
| 2.4 | Recolector de memoria (`GetPerformanceInfo` + `EnumPageFilesW`) | ✅ [PR #10](https://github.com/Junix1717/systempulse/pull/10), `de925c1` |
| 2.5 | Recolector de discos (capacidad + E/S como tasa) | ✅ [PR #11](https://github.com/Junix1717/systempulse/pull/11), `56abb05` |
| 2.6 | Recolector de red (tasas + filtro de interfaces virtuales) | ✅ [PR #12](https://github.com/Junix1717/systempulse/pull/12), `67e99d6` |
| 2.7 | Recolector de procesos (CPU normalizado, memoria, detalle bajo demanda) | ✅ [PR #13](https://github.com/Junix1717/systempulse/pull/13), `610cf28` |
| 2.8 | Sampler con temporización por deadline, broadcast y ring buffer | ✅ PR #14 (`e7db6da`): 10 min a 1 Hz sin deriva ([TESTING](TESTING.md)) |
| 2.9 | Suscripciones por tema | ✅ PR #15 (`7d3e061`): sin suscriptores, `process_samples` no crece |
| 2.10 | Benchmark de un ciclo completo | ✅ [PR #16](https://github.com/Junix1717/systempulse/pull/16), `42b2f76`: 1,24 ms sin procesos y 4,82 ms con procesos ([TESTING](TESTING.md)) |

Cierre de la fase (2026-12-14, rama `docs/close-phase-2`), con detalle en [TESTING.md](TESTING.md), «Pruebas manuales del cierre de la Fase 2»:

- **Pendrive USB (2.5):** `examples/disk_watch.rs` vio aparecer y desaparecer el volumen extraíble sin fallos ni plazos saltados.
- **PDH con Windows en es-MX (R9):** `scripts/locale-check.ps1` terminó OK con los nombres de contadores localizados activos.
- **Hallazgo:** con batería, PDH no da `% Processor Time` en el 4–8 % de las lecturas. El recolector devuelve `null` y las pruebas de CPU toleran huecos aislados. Queda pendiente decidir si se usa `GetSystemTimes` como respaldo del uso total.

## Fase 3 — Interfaz y tiempo real

Plan, arquitectura del frontend y **criterios de aceptación** de esta fase: [PHASE3.md](PHASE3.md). Los ID 3.1–3.9 se conservan de PHASE0; 3.10–3.12 son nuevas. La tabla sigue el **orden de ejecución**.

| ID | Tarea | Estado |
| --- | --- | --- |
| 3.10 | Respaldo del uso total de CPU con `GetSystemTimes` (campo `totalSource`) | ✅ [PR #19](https://github.com/Junix1717/systempulse/pull/19), `6f088c0`. Concordancia con PDH: 0,6–0,85 puntos de media enchufado y 0,9–1,75 con batería (con atípicos sueltos); con batería, 0 `null` en 600 lecturas ([TESTING](TESTING.md)) |
| 3.11 | Puente Tauri: sampler en el estado, streams cancelables (`engine::stream`) y comandos IPC | ✅ [PR #20](https://github.com/Junix1717/systempulse/pull/20), `5c2722b`. Ventana real (build embebido, CDP): 3 snapshots en 3 s, un solo stream activo tras 3 recargas, hilos estables y apagado ordenado en el log ([TESTING](TESTING.md)) |
| 3.1 | Sistema de diseño: tokens claro/oscuro, tipografía, densidad, página de muestra (barra de título nativa, D8) | ✅ Tokens claro/oscuro con contraste AA en 51 pares por tema (`check:contrast`, también en el CI); barra nativa sincronizada; página `/dev/styleguide` verificada por CDP sin peticiones externas. Corrige la CSP de estilos con el *critical CSS* de Angular ([PR #21](https://github.com/Junix1717/systempulse/pull/21), `d75f093`) |
| 3.2 | Shell: sidebar con las 11 secciones, rutas lazy, atajos | ✅ Barra lateral plegable con iconos Fluent (MIT), 4 secciones «Próximamente», un *chunk* por vista y `Ctrl+1…7`. Ventana real (build embebido, CDP): las 11 secciones abren, los atajos funcionan con teclado real y con 960 × 600 la barra se pliega sin desbordar. Corrige streams duplicados al volver a la vista general ([PR #22](https://github.com/Junix1717/systempulse/pull/22), `63e3590`) |
| 3.3 | `TelemetryService` + stores con signals | ✅ `TelemetryService`, `TelemetryStore` (una suscripción, precarga con `get_recent`), `StaticInfoStore`, `ProcessStore` (vive con la vista Procesos) y series en buffers circulares. Ventana real: historial precargado tras recargar y ningún stream de procesos abierto al salir, ni entrando y saliendo 5 veces seguidas ([TESTING](TESTING.md)). [PR #23](https://github.com/Junix1717/systempulse/pull/23) (`569db8a`) |
| 3.4 | Componentes compartidos (envoltorio de ECharts, sparkline, gauge, metric-card, data-table, pipes) | ✅ Formatos (D13), sparkline, gauge, metric-card, core-grid y unavailable en SVG y CSS propios; `sp-chart` sobre `echarts` 6.1 y `sp-data-table` sobre `@angular/cdk` 22.3. Build embebido: ECharts dibuja con la CSP actual, sin `unsafe-eval` ([TESTING](TESTING.md)). [PR #24](https://github.com/Junix1717/systempulse/pull/24) (`ea8a407`) |
| 3.5 | Vista Overview + medición de consumo exigida (ADR 0005) | ✅ Cuatro tarjetas con datos reales y datos del equipo, comprobados en la ventana real. Consumo (release, enchufado, ventana visible): app 0,15 % de CPU, backend 0,04 % y 36,9 MB, WebView2 163,7 MB privados; cumple el ADR 0005 ([TESTING](TESTING.md)). [PR #25](https://github.com/Junix1717/systempulse/pull/25) (`6543409`) |
| 3.6 | Vistas CPU, Memoria, Almacenamiento y Red (dos PR) | ✅ Primer PR, [#26](https://github.com/Junix1717/systempulse/pull/26) (`c05b7d7`): vistas CPU y Memoria, comparadas en la ventana real con el backend y con PDH y WMI (`verify-cpu-memory.mjs`); nombres de la barra lateral sin recortar. Consumo con la vista CPU abierta: app 0,35 % de CPU, backend 37,3 MB, WebView2 185,3 MB privados (dentro del ADR 0005). Segundo PR, [#27](https://github.com/Junix1717/systempulse/pull/27) (`970b11e`): vistas Almacenamiento y Red, comparadas con WMI, PDH y `Get-NetAdapter` (`verify-storage-network.mjs`); un pendrive real aparece y desaparece sin recargar (`verify-removable.mjs`, 2026-12-17) |
| 3.7 | Vista Procesos con virtual scroll, búsqueda, orden y detalle | ✅ Tabla virtualizada, búsqueda por nombre o PID, orden por columna y panel de detalle con «Parcial». Con > 500 procesos reales: scroll a 60 fps, búsqueda y orden en ≤ 16 ms, detalle de la app igual que Get-Process (`verify-processes.mjs`). Consumo con la vista abierta: app 0,29 % de CPU, backend 38,4 MB, WebView2 187,4 MB privados (dentro del ADR 0005). [PR #28](https://github.com/Junix1717/systempulse/pull/28), `7ebefa3` |
| 3.8 | Pausa al minimizar u ocultar la ventana | ✅ Pausa en el backend: WebView2 no avisa a la página al minimizar, así que `on_window_event` pausa el `StreamHub` (streams abiertos, sin envíos, sin recolectar procesos) y `TelemetryStore` rellena el hueco con `get_recent` al volver. Minimizada 30 s: 0 mensajes según el log (`sent` igual al pausar y al reanudar), series sin hueco (máx. 1016 ms) (`verify-pause.mjs`). Ocultar la ventana queda para el modo bandeja (v0.3). [PR #29](https://github.com/Junix1717/systempulse/pull/29), `ef85138` |
| 3.12 | Intervalo del sampler en caliente (`watch`) y `settings.json` | ✅ `Sampler::set_interval` por `watch`, aplicado al siguiente ciclo sin reiniciar el hilo (prueba de integración 1 s → 2 s → 1 s con los recolectores reales); módulo `config` con lectura que nunca falla (ausente o corrupto → valores por defecto + `warn!`), validación y escritura atómica; comandos `get_settings` y `update_settings`. En la app real (`verify-settings.mjs`): muestras cada ~2 s en caliente, 400 ms rechazado, persistencia tras reiniciar, archivo corrupto sin pánico. [PR #30](https://github.com/Junix1717/systempulse/pull/30), `a1d3938` |
| 3.9 | Settings mínimos con aplicación en caliente | ✅ Vista Configuración: intervalo (0,5; 1; 2 o 5 s), tema (sistema, claro u oscuro) y unidades (memoria y disco binarias o decimales; red en bits/s o bytes/s). `SettingsStore` carga los ajustes al arrancar, guarda cada cambio con `update_settings` (en orden, uno tras otro) y lo aplica sin reiniciar: tema en `ThemeService`, unidades en todas las vistas y ejes, y los minigráficos cubren 60 s con cualquier intervalo. En la app real (`verify-settings-view.mjs`): cada cambio pulsado en la vista se guarda y se ve al momento, y todo sigue igual tras reiniciar. [PR #31](https://github.com/Junix1717/systempulse/pull/31) · `7503029` |

## Fase 4 — Persistencia e historial

Plan, arquitectura y **criterios de aceptación** de esta fase: [PHASE4.md](PHASE4.md). Los de PHASE0 §12 quedan sustituidos.

| ID | Tarea | Estado |
| --- | --- | --- |
| 4.1 | Esquema + migraciones + `docs/DATABASE.md` | ✅ `store::open` y migrador propio, probados con base vacía, existente con datos, migración fallida a la mitad, base más nueva y 4 conexiones a la vez. [PR #34](https://github.com/Junix1717/systempulse/pull/34), `281808b` |
| 4.2 | Hilo escritor con lotes y WAL | ✅ `Store`: ventanas de 5 s, lotes de 30 s, recuperación de fallos y una sola instancia. Verificado en la app real con `verify-store.mjs`. **Puerta de memoria cumplida:** 38,1 MB de 40. [PR #35](https://github.com/Junix1717/systempulse/pull/35), `7d155c8` |
| 4.3 | Downsampling a 1 min y 1 h | ✅ `store::rollup`: coincide con un cálculo de referencia en SQL escrito aparte, también tras interrumpirlo y repetirlo. Verificado en la app real con `verify-store.mjs`. [PR #36](https://github.com/Junix1717/systempulse/pull/36), `b109424` |
| 4.4 | Retención + vacuum incremental | ✅ `store::retention`: borra por tramos lo que supera su plazo y nunca algo sin agregar; el archivo encoge; un reloj adelantado no borra datos válidos. Verificado en la app real con `verify-store.mjs`. [PR #37](https://github.com/Junix1717/systempulse/pull/37), `9bf00bb` |
| 4.5 | Comando `get_history` con selección de nivel y límite de puntos | ✅ `store::query`: los cuatro rangos coinciden con SQL escrito aparte, ≤ 1.440 puntos por serie. Con la base llena, peor caso 89 ms con el archivo fuera de la caché de Windows y 43 ms en caliente. Verificado en la app real con `verify-history.mjs`. Tras reiniciar el equipo, 30 días tarda 102 ms. [PR #38](https://github.com/Junix1717/systempulse/pull/38), `c2c1310` |
| 4.6 | Vista History | ✅ Cuatro gráficos con media y máximo, estadísticas, selector de unidad e interfaz, zoom compartido y estado del guardado. En la app real, las cifras de los cuatro rangos coinciden con SQL escrito aparte, los huecos quedan en blanco y nada se recorta en la ventana mínima (`verify-history.mjs`). [PR #39](https://github.com/Junix1717/systempulse/pull/39), `ddaf6d9` |
| 4.7 | Settings de almacenamiento y retención | ✅ Intervalo (1 a 60 s), retención de los tres niveles y tamaño en disco, sin reiniciar. Reducir la retención pide confirmación y se aplica en ~1 s. Verificado en la app real con `verify-storage-settings.mjs`. Rama `feat/storage-settings` |
| 4.8 | Prueba de estabilidad de 8 h y cierre del MVP (tag v0.1.0) | ⏳ |

## Fases 5–7

Detalladas a nivel de entregable en [PHASE0.md §12](PHASE0.md). Se desglosarán en tareas al llegar a cada una.

## Decisiones pendientes y cuándo hacen falta

Resueltas en la Fase 2: D6 (frecuencias y retención, [ADR 0006](adr/0006-frecuencias-y-retencion.md), 2026-12-13).

Resueltas al aprobar el plan de la Fase 3: D7 (envoltorio propio de ECharts), D8 (barra de título nativa en el MVP), D9 (interfaz en español) y D13 (unidades como el Administrador de tareas), en [ADR 0007](adr/0007-interfaz-fase-3.md) (2026-12-14).

Resueltas al aprobar el plan de la Fase 4: D14 (sin historial de procesos en el MVP), D15 (migrador propio), D16 (media y máximo en el nivel crudo) y D17 (el escritor lee el `broadcast`), en [ADR 0008](adr/0008-persistencia-fase-4.md) (2026-12-24).

| Decisión | Se necesita en |
| --- | --- |
| D11 — Inicio con Windows y modo bandeja | v0.3 |
| D12 — Firma de código del instalador | Fase 7 |
