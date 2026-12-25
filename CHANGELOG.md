# Changelog

Todos los cambios relevantes de SystemPulse se registran en este archivo.

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [Versionado Semántico](https://semver.org/lang/es/). Mientras no haya una versión publicada, todo se acumula en «Sin publicar». La primera versión será la **v0.1.0** (MVP, al terminar la Fase 4).

Cómo mantenerlo: cada PR que cambie algo visible para el usuario o para quien desarrolla añade una línea en «Sin publicar», en la sección que corresponda (Añadido, Cambiado, Corregido, Eliminado, Seguridad).

## [Sin publicar]

### Añadido

- El historial borra solo lo que supera su plazo (48 horas de detalle, 30 días por minuto y 365 días por hora) y devuelve el espacio al disco. Un reloj adelantado por error no borra datos válidos (tarea 4.4).
- El historial se resume por minuto y por hora (media, máximo, mínimo y, por hora, percentil 95), y se pone al día solo si la app se cerró a mitad (tarea 4.3).
- La app guarda el historial de CPU, memoria, disco y red mientras está abierta: media y máximo cada 5 s, en `%LOCALAPPDATA%\SystemPulse\systempulse.db`. Todavía no se puede consultar desde la interfaz. Resiste cierres forzados, disco lleno, base dañada y dos ventanas a la vez, y lo que no se pueda guardar se cuenta en el log. Script `verify-store.mjs` (tarea 4.2).
- Base de datos SQLite del historial: esquema con tres niveles de resolución y migraciones que se deshacen si fallan. Dependencia nueva: `rusqlite` (MIT, con SQLite incluido) (tarea 4.1).
- Vista Configuración: intervalo de muestreo (0,5 a 5 s), tema (sistema, claro u oscuro) y unidades (memoria y disco binarias o decimales; red en bits/s o bytes/s). Cada cambio se guarda y se aplica al momento en todas las vistas, sin reiniciar; los minigráficos de la vista general siguen mostrando 60 s con cualquier intervalo. Script `verify-settings-view.mjs` (tarea 3.9).
- Ajustes persistentes en `%LOCALAPPDATA%\SystemPulse\settings.json` (intervalo, tema y unidades) con los comandos `get_settings` y `update_settings`: el intervalo de muestreo cambia en caliente, sin reiniciar; un archivo corrupto no impide arrancar. Script `verify-settings.mjs` (tarea 3.12).
- Pausa con la ventana minimizada: el backend deja de enviar datos a la interfaz (y de recolectar procesos) mientras nadie los ve; al restaurar, los gráficos se rellenan sin hueco. Script `verify-pause.mjs` (tarea 3.8).
- Vista Procesos: tabla virtualizada con nombre, PID, CPU y memoria privada; búsqueda por nombre o PID; orden por columna; panel de detalle con ruta, usuario, inicio y proceso padre (que se puede abrir), con aviso «Parcial» cuando Windows niega datos sin permisos. Script `verify-processes.mjs` (tarea 3.7).
- Vistas Almacenamiento y Red: volúmenes con etiqueta, tipo, barra de capacidad (avisa por encima del 90 %), libre y actividad, y el gráfico del elegido; interfaces activas con adaptador, bajada y subida en bits/s, totales desde que se activaron y el gráfico de la elegida. Los pendrives aparecen y desaparecen sin recargar. Scripts `verify-storage-network.mjs` y `verify-removable.mjs` (tarea 3.6).
- Vistas CPU y Memoria: uso total con gráfico de 60 s o 5 min (las muestras de la fuente de respaldo se marcan), uso por procesador lógico con P/E, velocidad nominal y efectiva estimada, base por tipo de núcleo; memoria en uso, disponible, comprometida y archivo de paginación, con la diferencia con el Administrador de tareas explicada. Script `verify-cpu-memory.mjs`, que las compara con PDH y WMI, y opción `-View` de `measure-consumption.ps1` (tarea 3.6).
- Vista general con datos reales: CPU, memoria, disco y red con su último minuto, y los datos del equipo (procesador, núcleos, Windows, tiempo encendido). Sustituye a la página provisional. Script `verify-overview.mjs`, y `measure-consumption.ps1` comprueba que la ventana esté a la vista mientras mide (tarea 3.5).
- Componentes compartidos de la interfaz: tarjeta de métrica, minigráfico y anillo en SVG propio, cuadrícula de procesadores lógicos con etiqueta P/E y «—» con su motivo; formatos de tamaño, velocidad, bits/s, porcentaje, frecuencia y duración con las unidades del Administrador de tareas (tarea 3.4).
- Gráfico de líneas sobre ECharts, con huecos visibles, eje redondeado en la unidad mostrada y colores del tema, y tabla virtualizada con orden y selección por teclado. Dependencias nuevas: `echarts` (Apache-2.0) y `@angular/cdk` (MIT) (tarea 3.4).
- Telemetría en la interfaz: servicio único de acceso al backend, stores con signals y series de 5 minutos en buffers circulares, precargadas al abrir la ventana. Los procesos solo se recolectan mientras la vista Procesos está abierta (tarea 3.3).
- Marco de la app: barra lateral con las 11 secciones (iconos de Fluent UI System Icons, MIT), plegable a iconos con su botón y sola en ventanas estrechas; las secciones fuera del MVP se marcan «Próximamente»; cada vista se carga aparte y `Ctrl+1…7` abre las del MVP (tarea 3.2).
- Sistema de diseño: temas claro y oscuro con tokens CSS (colores por recurso, estados, tipografía del sistema con cifras de ancho fijo, espaciado compacto, foco visible y respeto de «reducir movimiento»), contraste WCAG AA comprobado en el CI (`npm run check:contrast`), tema que sigue a Windows o se fija a mano con la barra de título nativa sincronizada, y página de muestra `/dev/styleguide` solo en desarrollo (tarea 3.1).
- Recolector de CPU con métricas reales: uso total y por procesador lógico como el Administrador de tareas (PDH `% Processor Time`), frecuencia nominal (la «Velocidad» del Administrador de tareas) y frecuencia efectiva estimada (indicio de turbo o throttling), y datos fijos del equipo con la frecuencia base de cada núcleo (distingue P-cores y E-cores). Ejemplo `cpu_probe` y scripts `cpu-load.ps1` y `cpu-compare.ps1` para compararlo con el Administrador de tareas (tarea 2.3).
- Recolector de memoria: total, disponible, usada, memoria comprometida y archivo de paginación reales (`GetPerformanceInfo` y `EnumPageFilesW`). El archivo de paginación pasa a ser opcional (`null` si no se puede leer). Ejemplo `memory_probe` y script `memory-compare.ps1` que lo compara automáticamente con PDH y WMI (tarea 2.4).
- Recolector de discos: volúmenes con letra, etiqueta, sistema de archivos y tipo (SSD, HDD o extraíble), capacidad y espacio libre, y lectura y escritura en B/s por volumen. La capacidad pasa a ser opcional (`null` si no se puede leer). Ejemplo `disk_probe` y script `disk-compare.ps1` que lo compara automáticamente con PDH y WMI durante una escritura de 1 GB (tarea 2.5).
- Recolector de red: interfaces físicas y activas (sin Hyper-V, VPN, miniport WAN ni loopback, según el indicador `HardwareInterface` de Windows), con nombre, adaptador, recepción y envío en B/s y totales desde el arranque. Ejemplo `network_probe` y script `network-compare.ps1` que lo compara automáticamente con PDH y `Get-NetAdapterStatistics` (tarea 2.6).
- Recolector de procesos: todos los procesos (también los servicios de otras cuentas, sin elevación) con CPU normalizado entre los procesadores lógicos y conjunto de trabajo privado, como el Administrador de tareas; detalle bajo demanda (ruta, usuario, inicio y padre) que llega parcial, sin errores, cuando Windows niega el acceso. Ejemplo `process_probe` y script `process-compare.ps1` que lo compara automáticamente con PDH y `Get-Process` (tarea 2.7).
- Motor de muestreo (sampler): un hilo dedicado que produce un snapshot por segundo con plazos fijos (el retraso no se acumula), lo publica a varios receptores y guarda los últimos 5 minutos para que las vistas no arranquen vacías. Frecuencias y retención por defecto acordadas en el ADR 0006 (tarea 2.8).
- Suscripciones por tema: la lista de procesos solo se recolecta mientras alguna vista la pide.
- Respaldo del uso total de CPU: si PDH no da un valor válido (pasa con batería), el uso sale de `GetSystemTimes`, y el campo nuevo `totalSource` indica la fuente. `cpu_probe` muestra la fuente de cada muestra, admite un intervalo y resume al final (tarea 3.10).
- Puente de telemetría con la ventana: el backend arranca el motor de muestreo con la app y envía un snapshot por segundo a cada suscripción (push, sin polling), con procesos solo si se piden; comandos `get_static_info`, `get_recent`, `subscribe`, `unsubscribe` y `get_process_detail`; los streams se cierran al recargar la página y la app se apaga en orden. `StaticInfo` incluye la hora de arranque de Windows (`bootTimeMs`) para el tiempo encendido. Sustituye a `ping` y al heartbeat de prueba; script `verify-stream.mjs` (tarea 3.11).
- Benchmark de un ciclo de muestreo con `criterion` (tarea 2.10). Pruebas manuales del cierre de la Fase 2: ejemplo `disk_watch` (pendrive USB) y script `locale-check.ps1` (PDH con Windows en español).
- Contrato de los recolectores en `systempulse-core`: `trait Collector`, `SampleContext`, errores tipados `CollectError` (con `thiserror`) y `rate_per_sec` para convertir contadores en tasas; el CI genera la documentación de la API con `cargo doc` sin avisos (tarea 2.2).
- Modelos de dominio del MVP (`Snapshot`, CPU, memoria, discos, red, procesos e información estática) en `systempulse-core`, con tipos TypeScript generados por `ts-rs` en `src/app/core/generated`; el CI falla si están desactualizados (tarea 2.1).
- Ventana de escritorio con Tauri 2 y frontend Angular 22 (zoneless, signals), con CSP restrictiva y capabilities mínimas (tarea 1.4).
- Comando `ping` y canal de heartbeat: primera comunicación entre Angular y Rust, tanto petición/respuesta como streaming desde el backend (tarea 1.7, [#3](https://github.com/Junix1717/systempulse/pull/3)).
- Logs estructurados con `tracing` en `%LOCALAPPDATA%\SystemPulse\logs`: un archivo por día (se conservan 14), escritura sin bloquear, filtro con `SYSTEMPULSE_LOG` y registro de los `panic` (tarea 1.8, [#4](https://github.com/Junix1717/systempulse/pull/4)).
- Workspace de Cargo con el núcleo `systempulse-core`, independiente de Tauri (tarea 1.3, [ADR 0001](docs/adr/0001-workspace-core-separado.md)).
- Herramientas de calidad: rustfmt, clippy con lints estrictos (`unsafe` y `println!` prohibidos), cargo-deny, ESLint, Prettier y Vitest (tarea 1.5).
- CI en GitHub Actions sobre `windows-latest`, con las actions fijadas por SHA (tarea 1.6, [#1](https://github.com/Junix1717/systempulse/pull/1)).
- Script de comprobación del entorno de desarrollo `docs/setup-check.ps1` (tarea 1.1).
- Scripts de verificación de la ventana real por CDP en `scripts/` (streams y CSP).
- Objetivos de consumo ([ADR 0005](docs/adr/0005-objetivos-de-consumo.md)) y script `scripts/measure-consumption.ps1` para medir el backend y WebView2 por separado; línea base de la app vacía en `docs/TESTING.md` (tarea 1.10).
- Documentación: README, CHANGELOG, REQUIREMENTS, ARCHITECTURE, ROADMAP, DATABASE, TESTING y ADR 0001–0005.
- Licencia dual MIT OR Apache-2.0 ([ADR 0004](docs/adr/0004-licencia-y-repo-publico.md)).

### Corregido

- En la barra lateral desplegada, «Próximamente» recortaba los nombres de Historial, Diagnóstico y Alertas. Ahora va debajo del nombre, con la versión en que llega la sección (tarea 3.6, antes de publicarse).
- Con estilos globales, el *critical CSS* de Angular hacía que Tauri añadiera un nonce a `style-src` y el navegador bloqueara los estilos de los componentes en el build embebido. Se desactiva el *inlining* y `check-csp.mjs` lo comprueba (tarea 3.1, antes de publicarse).
- Volver a la vista general abría otro stream de telemetría sin cerrar el anterior, y el backend enviaba a todos. Ahora hay una sola suscripción por página (tarea 3.2, antes de publicarse).
- Cada recarga de la página dejaba un hilo de heartbeat huérfano, porque `Channel::send` sigue devolviendo `Ok` sin receptor. Ahora solo hay un heartbeat activo (tarea 1.7, antes de publicarse).
- Las pruebas de CPU ya no fallan de forma intermitente con batería: en ese estado, Windows no puede calcular el uso de CPU en el 4–8 % de las lecturas, y las pruebas ahora toleran esos huecos aislados.

[Sin publicar]: https://github.com/Junix1717/systempulse/commits/main
