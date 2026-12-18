# SystemPulse — Plan de la Fase 3: Interfaz y tiempo real

> **Estado: aprobado por el usuario el 2026-12-14**, con las recomendaciones de la sección 9 tal cual ([ADR 0007](adr/0007-interfaz-fase-3.md)).

Este documento amplía [PHASE0.md §12](PHASE0.md) con lo aprendido en la Fase 2. Al aprobarse, sus tareas pasan a [ROADMAP.md](ROADMAP.md) y los criterios de aceptación de esta fase viven aquí.

## 1. Punto de partida

- **Backend listo:** cinco recolectores reales (CPU, memoria, discos, red y procesos). El sampler a 1 Hz tiene ring buffer de 300 snapshots y suscripción por tema. Un ciclo cuesta 1,2 ms, o 4,8 ms con procesos.
- **Lo que falta en `src-tauri`:** solo tiene `ping` y el heartbeat de prueba de la 1.7. **Nadie arranca el sampler ni envía snapshots a la UI.** PHASE0 no tenía una tarea para eso: se añade aquí como 3.11.
- **Lo que falta en el frontend:** un placeholder y `BackendProbe`. Los tipos TS generados (`Snapshot`, `StaticInfo`, etc.) ya existen.
- **Huecos detectados en el núcleo:**
  - El sampler no puede cambiar el intervalo sin reiniciarse, y la 3.9 lo exige.
  - El modelo no tiene uptime, que Overview necesita.
  - Con batería, PDH deja huecos en el uso de CPU (ver §2).

## 2. Evaluación de `GetSystemTimes` como respaldo del uso de CPU

**Objetivo (pedido del usuario):** usar `GetSystemTimes` solo cuando PDH no dé un valor válido de uso total. PDH sigue siendo la fuente principal.

### Viabilidad: alta

- **La API:** `GetSystemTimes(idle, kernel, user)` devuelve tiempos acumulados del sistema en unidades de 100 ns. El kernel incluye el tiempo ocioso. Uso = `1 − Δidle / (Δkernel + Δuser)`, con las mismas tasas por delta que ya usamos (`rate_per_sec` y lectura anterior).
- **Sin dependencias nuevas:** está en `Win32_System_Threading`, una feature del crate `windows` que ya está activada.
- **`unsafe` mínimo:** una llamada FFI con tres punteros a `FILETIME`. Iría en un módulo nuevo `collect/systimes.rs` con su `// SAFETY:`.
- **Coste:** microsegundos. Se puede leer en todos los ciclos.
- **Evidencia previa:** en el diagnóstico de la Fase 2, `GetSystemTimes` no tuvo anomalías en los mismos instantes en que PDH devolvía `PDH_CALC_NEGATIVE_DENOMINATOR` (TESTING, «Hallazgo: uso de CPU no válido con batería»).

### Diseño propuesto

1. `CpuCollector` lee `GetSystemTimes` **en cada ciclo**, aunque PDH funcione. Así la lectura anterior cubre siempre el mismo intervalo que PDH, y el respaldo está listo en cuanto PDH falla. Sin esto, el primer valor de respaldo promediaría un intervalo distinto.
2. La decisión va en una función pura, fácil de probar: `elegir_total(pdh: Option<f32>, systimes: Option<f32>) -> (Option<f32>, CpuUsageSource)`. PDH tiene prioridad; si no es válido, se usa `GetSystemTimes`; si tampoco lo es, `None`.
3. **Transparencia (regla 8):** un campo nuevo `CpuMetrics.total_source: Option<CpuUsageSource>` (`Pdh` o `SystemTimes`, y `null` si no hay valor). La UI puede marcar sutilmente el punto de respaldo, y las pruebas pueden contar los respaldos. Esto cambia el modelo y regenera los tipos TS.
4. Log: un `warn!` al empezar a usar el respaldo y otro al volver a PDH (el mismo patrón `report`), no uno por segundo.

### Limitaciones (se documentan, no se ocultan)

- **Solo da el total, no el uso por núcleo.** En esos ciclos `per_core_pct` sigue con huecos; la UI los dibuja como huecos.
- **No es exactamente la misma métrica.** PDH `% Processor Time` y `GetSystemTimes` miden el tiempo no ocioso con bases de tiempo distintas. Hay que medir cuánto se separan cuando ambos son válidos; se espera poco, del orden de 1–2 puntos.
- **Resolución:** los tiempos avanzan por *ticks* de reloj (~15,6 ms). En 1 s con 12 procesadores eso da ~0,13 puntos, suficiente.
- **Equipos con más de 64 procesadores lógicos:** el comportamiento con varios grupos de procesadores no se puede probar en este equipo (12 hilos, un grupo). Se documenta como no verificado.
- **Alcance:** solo cubre lecturas sueltas no válidas. Si la consulta PDH entera no se puede abrir, el recolector sigue devolviendo error como hasta ahora; ampliar el respaldo a ese caso sería otra decisión.
- **La UI sigue necesitando dibujar huecos.** El respaldo los reduce en el total, pero no los elimina del uso por núcleo.

### Pruebas necesarias antes de darla por buena

| Prueba | Tipo | Criterio |
| --- | --- | --- |
| Cálculo de uso a partir de deltas de `FILETIME` (normal, contador que retrocede, delta cero, 100 % y 0 %) | Unitaria | `None` cuando no hay delta válido; resultado recortado a 0–100 |
| `elegir_total` en las 4 combinaciones (PDH sí o no × respaldo sí o no) | Unitaria | PDH siempre gana; la fuente se informa bien |
| Concordancia PDH frente a `GetSystemTimes`, enchufado, en reposo y con carga (`scripts/cpu-load.ps1`) | Integración / script | Diferencia media ≤ 2 puntos y máxima ≤ 5 (umbral a confirmar con la primera medición) |
| Con batería, 300 lecturas | Manual-automatizada | `total_pct` nunca es `null`; se registra cuántas veces actuó el respaldo |
| `scripts/cpu-compare.ps1` frente al Administrador de tareas | Script existente | Sin empeorar el error medio de 1,3 puntos |
| Sin regresiones | CI | Las 9 comprobaciones en verde |

**Recomendación:** hacerlo como primera tarea de la Fase 3 (3.10). Es pequeña, cambia el modelo de CPU antes de que la UI dependa de él y elimina la mayoría de los huecos del gráfico de CPU total con batería.

## 3. Tareas y orden de ejecución

Se mantienen los ID de PHASE0 (3.1–3.9), porque otros documentos los citan: por ejemplo, el ADR 0005 exige el consumo en la 3.5. Las tareas nuevas reciben los ID 3.10 a 3.12. **El orden de ejecución es el de esta tabla, no el numérico.**

| Orden | ID | Tarea | Depende de |
| --- | --- | --- | --- |
| 1 | **3.10** | Respaldo de uso total de CPU con `GetSystemTimes` (§2) | — |
| 2 | **3.11** | Puente Tauri: sampler en el estado de la app, streams con cancelación y comandos IPC | 3.10 |
| 3 | 3.1 | Sistema de diseño: tokens claro y oscuro, tipografía, densidad, página de muestra | — |
| 4 | 3.2 | Shell: sidebar con las 11 secciones, rutas lazy y atajos | 3.1 |
| 5 | 3.3 | `TelemetryService` y stores con signals | 3.11, 3.2 |
| 6 | 3.4 | Componentes compartidos (envoltorio de ECharts, sparkline, gauge, metric-card, data-table, pipes) | 3.1 |
| 7 | 3.5 | Vista Overview + **medición de consumo exigida** (ADR 0005) | 3.3, 3.4 |
| 8 | 3.6 | Vistas CPU, Memoria, Almacenamiento y Red (dos PR: CPU + Memoria; Almacenamiento + Red) | 3.5 |
| 9 | 3.7 | Vista Procesos: virtual scroll, búsqueda, orden y panel de detalle | 3.3, 3.4 |
| 10 | 3.8 | Pausa al minimizar u ocultar la ventana | 3.3 |
| 11 | **3.12** | Intervalo del sampler en caliente (`watch`) y configuración persistente (`settings.json`) | 3.11 |
| 12 | 3.9 | Vista Settings mínimos (intervalo, tema y unidades) con aplicación en caliente | 3.12 |

### Contenido de las tareas nuevas

- **3.11 Puente Tauri.**
  - `src-tauri` arranca el `Sampler` en `setup` y lo guarda en `State`. Lo para en `RunEvent::Exit`.
  - Comandos:
    - `get_static_info`;
    - `get_recent` (ring buffer, para precargar los gráficos);
    - `subscribe(topics, channel) -> id` y `unsubscribe(id)`;
    - `get_process_detail(pid)`.
  - Se retiran `ping` y el heartbeat de la 1.7, cuyo papel pasa a cumplirlo el stream real. Sus scripts de verificación se adaptan.
  - **La lógica del stream va en el núcleo** (`engine::stream`), no en `src-tauri` (ADR 0001):
    - una tarea por suscripción lee del broadcast y quita los procesos a quien no los pidió;
    - ignora `Lagged` (solo importa el último snapshot);
    - se cancela de forma explícita, porque `Channel::send` sigue devolviendo `Ok` tras recargar la página;
    - envía a través de un trait `SnapshotSink`, que `src-tauri` implementa con `Channel`.

    Así se prueba sin Tauri.
  - Una recarga de la página invalida todas las suscripciones anteriores (contador de generación, como el heartbeat).

    > **Al implementarlo (3.11):** en lugar de una tarea tokio por suscripción, un solo hilo de reparto (`StreamHub`) atiende todos los streams, sin añadir features de tokio; y la recarga se detecta con `Builder::on_page_load` (`PageLoadEvent::Started`), que cierra todos los streams, en lugar de un contador de generación. El efecto es el mismo. Detalle en `docs/ARCHITECTURE.md`.
  - Se añade `boot_time_ms` a `StaticInfo` para el uptime.
- **3.12 Intervalo en caliente.**
  - El sampler recibe el intervalo por `tokio::sync::watch`. Al cambiarlo, reinicia `t0` en el siguiente ciclo, sin reiniciar el hilo ni los recolectores.
  - Rango validado: 500 ms a 5 s (ADR 0006).
  - Configuración en `%LOCALAPPDATA%\SystemPulse\settings.json`:
    - módulo `config` del núcleo, con `serde` y `serde_json`, que ya son dependencias;
    - validación al leer;
    - un archivo corrupto se registra y se sustituye por los valores por defecto, sin pánico;
    - escritura atómica (archivo temporal + renombrado).

  Va antes de la vista Settings para que la 3.9 sea solo interfaz.

## 4. Arquitectura del frontend

```text
src/
├─ styles/                 # tokens.scss (temas), typography.scss, layout.scss, reset
└─ app/
   ├─ core/
   │  ├─ generated/        # tipos ts-rs (no se editan a mano)
   │  ├─ tauri/            # TelemetryService: único sitio que importa @tauri-apps/api
   │  ├─ stores/           # TelemetryStore, StaticInfoStore, SettingsStore (signals)
   │  ├─ series/           # SeriesBuffer: buffer circular de números (Float64Array)
   │  └─ lifecycle/        # visibilidad de la ventana (pausa, 3.8)
   ├─ shared/
   │  ├─ components/       # chart, sparkline, gauge, metric-card, data-table, unavailable, core-grid
   │  └─ pipes/            # bytes, rate, bits, percent, frequency, duration
   ├─ layout/              # shell, sidebar
   └─ features/            # una carpeta por vista, cargada con loadComponent (lazy)
      ├─ overview/ cpu/ memory/ storage/ network/ processes/ settings/
      └─ coming-soon/      # GPU, History (Fase 4), Diagnostics, Alerts
```

Reglas:

- **Un único punto de contacto con Tauri:** `TelemetryService`. Ningún componente importa `@tauri-apps/api`; así, en las pruebas basta con sustituir un servicio. (Precisado en la 3.1: la regla es la carpeta `core/tauri/`, donde también vive `setWindowTheme` para la barra nativa.)
- **Stores con signals:**
  - `TelemetryStore` expone `latest: Signal<Snapshot | null>` y señales derivadas (`computed`) por vista, por ejemplo `cpuTotal` o `memoryUsedPct`.
  - Las series de 60 s / 5 min **no** son arrays dentro de signals, porque copiar 300 puntos por segundo y por serie es desperdicio. Viven en `SeriesBuffer`, un buffer circular preasignado, y una señal `revision` avisa a los gráficos de que hay datos nuevos.
- **Componentes `OnPush` en la práctica:** la app es zoneless, así que solo se repinta lo que lee una señal que cambió.
- **Gráficos fuera de la detección de cambios:**
  - el envoltorio de ECharts llama a `setOption` desde un `effect` que solo lee `revision`;
  - `animation: false`;
  - `dispose()` en `ngOnDestroy`, para que no haya fugas en las 8 h de la 4.8.
- **Datos ausentes:** `null` se muestra como «—» con un tooltip que explica el motivo (por ejemplo, «No disponible sin driver» para la temperatura, según el ADR 0002). En los gráficos, `connectNulls: false`: un hueco es un hueco, nunca un 0.

## 5. Componentes compartidos (3.4)

| Componente | Qué hace | Implementación |
| --- | --- | --- |
| `sp-chart` | Gráfico de líneas o áreas de una o varias series | Envoltorio propio de ECharts (D7), importación modular (`LineChart`, `Grid`, `Tooltip`, `CanvasRenderer`). Actualiza sin recrear la instancia y redimensiona con `ResizeObserver` |
| `sp-sparkline` | Mini-gráfico de 60 s en las tarjetas | **SVG propio, sin ECharts.** Son 4 o más a la vez y una instancia de ECharts por tarjeta cuesta memoria (riesgo R1). Una `polyline` con huecos es suficiente |
| `sp-gauge` | Anillo de porcentaje | SVG propio |
| `sp-metric-card` | Título, valor principal, secundario y sparkline | Composición de los anteriores |
| `sp-core-grid` | Cuadrícula de uso por procesador lógico, con etiqueta P o E | CSS grid + color por nivel. Que escale hasta 64 núcleos sin rediseño |
| `sp-data-table` | Tabla virtualizada con orden y selección | `@angular/cdk` `ScrollingModule` (altura de fila fija) |
| `sp-unavailable` | «—» con motivo accesible | Texto + `title` / `aria-describedby` |
| Pipes | `bytes` (GB binarios como el Administrador de tareas, o decimales), `rate` (B/s), `bits` (Kbps/Mbps), `percent`, `frequency` (GHz), `duration` (uptime) | Puros, con pruebas unitarias; formato de números según el idioma de la interfaz |

## 6. Vistas

| Vista | Contenido (alcance del MVP, PHASE0 §11) |
| --- | --- |
| **Overview** | 4 tarjetas: CPU, memoria, disco (actividad de lectura + escritura) y red (subida + bajada), con sparkline de 60 s. Información del equipo: modelo, núcleos, Windows, equipo, uptime. Temperatura: «No disponible sin driver» |
| **CPU** | Gráfico de uso total (60 s, con opción de 5 min desde el ring buffer); cuadrícula por procesador lógico con P/E; frecuencia nominal y **efectiva estimada**, rotulada como indicio, nunca como medida; modelo, núcleos físicos y lógicos, base por tipo de núcleo; marca discreta en los puntos de respaldo (§2) |
| **Memoria** | En uso, disponible, total y %; comprometida (usada / límite); archivo de paginación; gráfico de 60 s. Nota sobre la diferencia con el «En uso» del Administrador de tareas (lista modificada, REQUIREMENTS) |
| **Almacenamiento** | Lista de volúmenes con letra, etiqueta, tipo, barra de capacidad y libre, y lectura / escritura en B/s; gráfico del volumen seleccionado. Los extraíbles aparecen y desaparecen sin recargar |
| **Red** | Interfaces activas con nombre y adaptador; subida y bajada (bits/s por defecto, como el Administrador de tareas) y totales; gráfico de la interfaz seleccionada |
| **Procesos** | Tabla virtualizada: nombre, PID, CPU % y memoria (privado). Búsqueda por nombre o PID, orden por columna, panel de detalle (`get_process_detail`) con ruta, usuario, inicio y padre, e indicador «parcial» cuando Windows niega el acceso. Solo esta vista se suscribe al tema `processes` |
| **Settings** | Intervalo (0,5–5 s), tema (sistema, claro u oscuro), unidades de memoria y disco (binarias o decimales) y de red (bits o bytes) |
| **GPU, Diagnostics, Alerts** | En la navegación, desactivadas, con «Próximamente» |
| **History** | En la navegación, desactivada hasta la Fase 4 |

## 7. Diseño visual (3.1)

- **Estilo:** herramienta de escritorio densa y sobria, más cerca de un panel técnico que de una web. Sin Angular Material.
- **Temas:** claro y oscuro con *custom properties* CSS (`--sp-bg`, `--sp-surface`, `--sp-text`, `--sp-muted`, `--sp-border`, etc.). Por defecto se sigue el tema de Windows (`prefers-color-scheme`), y Settings permite fijarlo.
- **Color por recurso,** que se mantiene en todas las vistas, con contraste comprobado (WCAG AA para texto) en ambos temas: CPU azul, memoria violeta, disco verde, red naranja. Estados aparte: aviso (ámbar), no disponible (gris) y respaldo (punteado).
- **Tipografía:** la del sistema (`Segoe UI Variable`, con `Segoe UI` de respaldo), sin descargar fuentes (CSP `font-src 'self'`). Cifras con `font-variant-numeric: tabular-nums`, para que los números no «bailen» al actualizarse cada segundo.
- **Disposición:** sidebar de ~220 px, plegable a iconos; contenido en cuadrícula. Funciona en la ventana mínima de 960 × 600.
- **Gráficos:** eje Y fijo de 0 a 100 en porcentajes (si no, un 3 % parecería un pico), rejilla tenue, sin animación y tooltip con la hora local.
- **Accesibilidad:**
  - navegación completa con teclado y foco visible;
  - **sin `aria-live` en los valores que cambian cada segundo**, para no saturar el lector de pantalla;
  - respeta `prefers-reduced-motion`.
- **Iconos:** SVG en línea propios o de un set con licencia MIT copiado al repo. Sin fuentes de iconos externas.
- Entregable de la 3.1: una página de muestra (`/dev/styleguide`, solo en desarrollo) con todos los tokens y componentes en ambos temas.

## 8. Estrategia de actualización en tiempo real

```text
Sampler (hilo, 1 Hz) ──broadcast──► StreamHub (núcleo, un hilo para todos los streams)
                                        │  quita procesos si no se pidieron
                                        │  ignora Lagged, cancelable
                                        ▼
                               SnapshotSink = tauri::ipc::Channel
                                        ▼
TelemetryService ──► TelemetryStore.latest (signal) + SeriesBuffer + revision
                                        ▼
                     computed por vista  ·  effect → chart.setOption
```

1. **Push, no polling:** una suscripción `system` para toda la app, abierta al arrancar el shell, y una suscripción `processes` que abre la vista Procesos y cierra al salir de ella (`DestroyRef`).
2. **Precarga:** al arrancar, `get_recent()` rellena los `SeriesBuffer` con los últimos 5 minutos, así los gráficos no empiezan vacíos.
3. **Ritmo:** la UI recibe exactamente lo que produce el sampler (1 Hz por defecto). No hay temporizadores en el frontend.
4. **Tamaño de los mensajes:** un snapshot sin procesos son unos pocos KB de JSON; con ~310 procesos, unos 40–50 KB por segundo y solo mientras la vista Procesos esté abierta. Si la medición de la 3.7 muestra que es un problema (riesgo R7), se pasaría a enviar diferencias; no se hace por adelantado.
5. **Pausa (3.8):** con la ventana minimizada u oculta (`visibilitychange` en WebView2 y eventos de ventana de Tauri), el frontend cancela sus suscripciones y el backend deja de enviar. El sampler **sigue** muestreando, porque la Fase 4 persistirá datos sin la UI. Al volver, `get_recent()` rellena el hueco.
   - **Cambio aprobado el 2026-12-18:** WebView2 no emite `visibilitychange` al minimizar ni al ocultar la ventana, así que la pausa la hace el **backend** (`on_window_event` → `StreamHub::set_paused`) sin cerrar los streams; el frontend solo rellena el hueco con `get_recent()` al ver el salto de tiempo. Ocultar la ventana no genera eventos: el modo bandeja (v0.3) llamará a la pausa él mismo.
6. **Recarga de la página:** el backend cierra las suscripciones antiguas al empezar a cargar la página nueva (`on_page_load`, implementado en la 3.11; lección de la 1.7).
7. **Cambio de intervalo (3.12):** `watch` → el sampler aplica el nuevo plazo en el siguiente ciclo; la UI no necesita reconectarse.

## 9. Decisiones de la fase

| Decisión | Opciones | Recomendación |
| --- | --- | --- |
| **D7** Gráficos | Envoltorio propio de ECharts frente a `ngx-echarts` | **Propio** (~60–100 líneas): control de `setOption`, `resize` y `dispose`, y una dependencia menos. Sparklines y gauge en SVG propio |
| **D8** Barra de título | Nativa de Windows frente a personalizada (sin marco) | **Nativa en el MVP**, con el tema claro u oscuro sincronizado (`theme` de la ventana de Tauri). Una barra propia obliga a reimplementar arrastre, botones, doble clic y los *snap layouts* de Windows 11, y es fácil hacerlo mal. Se puede revisar en la Fase 6 |
| **D9** Idioma de la interfaz | Español, inglés o i18n desde el inicio | **Español**, con los textos de interfaz agrupados por vista para poder traducirlos después. Montar i18n completo ahora duplica el trabajo de cada vista. Nombres técnicos sin traducir donde el Administrador de tareas tampoco los traduce |
| **D13** Unidades por defecto | Binarias o decimales; red en bits/s o bytes/s | **Como el Administrador de tareas:** memoria y disco en unidades binarias rotuladas «GB» / «MB» (1 GB = 1024³ B) y red en **bits/s** (Kbps / Mbps). Así se pueden comparar a simple vista. Configurable en Settings |
| Respaldo de CPU | Campo `totalSource` en el modelo frente a solo registrarlo en el log | **Campo en el modelo:** la UI y las pruebas pueden verlo (regla 8) |
| Orden de tareas | El de la tabla de §3 | Empezar por 3.10 y 3.11 (backend), luego el diseño |

**Aprobadas tal cual el 2026-12-14** y registradas en [ADR 0007](adr/0007-interfaz-fase-3.md).

## 10. Dependencias nuevas

| Paquete | Dónde | Tarea | Licencia | Justificación |
| --- | --- | --- | --- | --- |
| `echarts` | npm | 3.4 | Apache-2.0 (incluye `zrender`, BSD-3-Clause) | Gráficos de líneas con miles de puntos y renderizado en canvas; con importación modular solo entra lo que se usa |
| `@angular/cdk` | npm | 3.4 | MIT | Virtual scroll de la tabla de procesos y utilidades de accesibilidad (foco, teclado), sin el aspecto de Material |

- **Rust: ninguna prevista.** `GetSystemTimes` usa una feature ya activada; `watch` está en `tokio` (feature `sync`, ya activada); `serde_json` ya está.
- La cancelación de streams se hará con `tokio::sync::watch` o con un `oneshot`, sin añadir `tokio-util`. Si hiciera falta `CancellationToken`, se justificaría aparte.
- `@tauri-apps/api` ya incluye `mocks` (`mockIPC`) para las pruebas del frontend.

## 11. Criterios de aceptación por tarea

| ID | Criterio |
| --- | --- |
| 3.10 | Pruebas de §2 en verde; con batería, `total_pct` sin `null` en 300 lecturas; concordancia PDH frente a `GetSystemTimes` medida y documentada; error frente al Administrador de tareas sin empeorar |
| 3.11 | Pruebas del núcleo con un `SnapshotSink` falso: el stream entrega snapshots; quita los procesos si no se pidieron; termina al cancelarlo; tras `unsubscribe`, `process_samples` deja de crecer. En la ventana real (CDP): llegan snapshots a 1 Hz y, tras recargar, hay **una** suscripción activa, no dos. La app se cierra de forma ordenada (log) |
| 3.1 | Página de muestra con todos los tokens y componentes en ambos temas; contraste AA comprobado; sin peticiones de red externas |
| 3.2 | Las 11 secciones navegan; las no disponibles aparecen desactivadas con «Próximamente»; rutas lazy (un *chunk* por vista en `npm run build`); atajos `Ctrl+1…7` |
| 3.3 | Pruebas con `mockIPC`: el store se actualiza con cada mensaje; al salir de Procesos se llama a `unsubscribe`; los buffers no superan su capacidad |
| 3.4 | Pruebas unitarias de pipes y componentes; el chart actualiza sin recrear la instancia (prueba que espía `init`) y llama a `dispose` al destruirse; los huecos (`null`) no se dibujan como 0 |
| 3.5 | Datos reales a 1 Hz en la ventana real; **consumo medido con `scripts/measure-consumption.ps1` (release, enchufado): app completa < 3 % de CPU, backend < 1 % y < 40 MB, WebView2 < 250 MB de memoria privada** (ADR 0005) |
| 3.6 | Cada vista cubre lo listado en §6; comparación automática de los valores mostrados frente a los scripts `*-compare.ps1` (lectura del DOM por CDP); un pendrive aparece y desaparece en Almacenamiento sin recargar |
| 3.7 | Con ≥ 500 procesos reales (se lanzan procesos ociosos temporales y se cierran al acabar), scroll a > 50 fps medido con una traza de rendimiento por CDP; la búsqueda y el orden responden en < 100 ms; el detalle de un proceso protegido muestra «parcial» sin error |
| 3.8 | Con la ventana minimizada, 0 mensajes IPC durante 30 s (contador en el log del backend); al restaurar, los gráficos se rellenan sin hueco visible |
| 3.12 | Cambiar el intervalo de 1 s a 2 s y volver: el siguiente plazo usa el nuevo valor sin reiniciar el hilo (prueba de integración); `settings.json` corrupto → valores por defecto y `warn!`; escritura atómica |
| 3.9 | El intervalo, el tema y las unidades se aplican sin reiniciar y sobreviven a un reinicio de la app |

## 12. Estrategia de pruebas

- **Rust (núcleo):**
  - unitarias de `systimes`, `elegir_total`, `engine::stream` con un sink falso y `config`;
  - integración con recolección real, como en la Fase 2.
  - Los dobles de prueba solo viven en `#[cfg(test)]`.
- **Frontend (Vitest):**
  - pipes y `SeriesBuffer` (pruebas puras);
  - stores y `TelemetryService` con `mockIPC`;
  - componentes con `TestBed` (sin navegador real).
  - Los datos falsos solo viven en archivos `*.spec.ts` o fixtures de prueba (regla 7).
- **Ventana real (CDP), con los scripts actuales en `scripts/` ampliados:**
  - llegada de snapshots;
  - una sola suscripción tras recargar;
  - `unsubscribe` al salir de Procesos;
  - cero tráfico minimizada;
  - CSP con el build embebido (`check-csp.mjs`), comprobando que ECharts no necesita `unsafe-eval`;
  - comparación de los valores mostrados con los scripts `*-compare.ps1`.
- **Consumo:** `scripts/measure-consumption.ps1` en la 3.5 (exigido) y otra vez al terminar la fase, con todas las vistas.
- **Sin Playwright:** sigue siendo opcional, para la Fase 6 (PHASE0). Las verificaciones de ventana real se hacen por CDP, como hasta ahora.

## 13. Riesgos de la fase

| # | Riesgo | Prob. | Impacto | Mitigación |
| --- | --- | --- | --- | --- |
| F3-1 | WebView2 + ECharts superan los objetivos de consumo (R1) | Media | Alto | Sparklines y gauge en SVG; pocas instancias de ECharts; `animation: false`; pausa al ocultar; medir en la 3.5 **antes** de hacer el resto de vistas |
| F3-2 | Fugas de memoria por gráficos o suscripciones no liberados | Media | Alto | `dispose` y `DestroyRef` en todos los componentes; pruebas que lo verifican; la prueba de 8 h de la 4.8 lo confirma |
| F3-3 | Suscripciones duplicadas tras recargar (`Channel::send` devuelve `Ok`) | Alta si no se trata | Medio | Contador de generación + `unsubscribe` explícito; verificación por CDP |
| F3-4 | El tráfico IPC con procesos satura la UI (R7) | Baja | Medio | Solo con la vista abierta; medirlo en la 3.7; diferencias solo si hace falta |
| F3-5 | Valores en pantalla distintos del Administrador de tareas por formato (unidades, redondeo) | Media | Medio | Unidades como el Administrador de tareas (D13); comparación automática del DOM con los scripts |
| F3-6 | Huecos de CPU con batería se ven como caídas a 0 | Alta sin tratar | Medio | Respaldo 3.10 para el total; `connectNulls: false`; prueba del componente |
| F3-7 | La CSP bloquea algo de ECharts o de la CDK en el build embebido | Baja | Medio | Verificar con `check-csp.mjs` en la 3.4, no al final |
| F3-8 | Cambio de intervalo en caliente rompe la temporización por deadline | Media | Medio | Reiniciar `t0` al cambiar; pruebas de temporización como las de la 2.8 |
| F3-9 | La cuadrícula de núcleos no escala a CPU con muchos hilos | Baja | Bajo | Diseño en cuadrícula adaptable, probado con datos de prueba de 64 núcleos en el spec |
| F3-10 | Alcance: la fase es la más grande hasta ahora | Alta | Medio | 12 tareas pequeñas con un PR cada una (la 3.6 en dos); no añadir funcionalidades fuera del MVP (ADR 0003) |
| F3-11 | Pruebas por CDP frágiles por tiempos | Media | Bajo | Esperas por condición, no por tiempo fijo; repetir en caso de duda como en la Fase 2 |

## 14. Qué queda fuera de la Fase 3

- Historial persistente, vista History y settings de retención (Fase 4).
- Alertas, exportación, GPU, bandeja, anomalías y diagnósticos (v0.2–v0.4).
- Barra de título personalizada (D8: nativa en el MVP) e i18n (D9: interfaz en español).
