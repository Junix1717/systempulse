# Requisitos de SystemPulse

_Última actualización: 2026-12-13 (tarea 1.9, versión inicial)._

Este documento reúne los requisitos del sistema y, sobre todo, **define con precisión cada métrica**: qué significa, de dónde sale y cómo se comprueba. Es la referencia cuando un valor de SystemPulse no coincide con el del Administrador de tareas (riesgo R4 de PHASE0).

Fuentes: [BRIEF.md](BRIEF.md) §3–§4 (requisitos del usuario) y [PHASE0.md](PHASE0.md) §1 (viabilidad) y §11 (alcance del MVP). Si este documento y esos se contradicen, prevalecen ellos y se corrige este.

**Estado de las definiciones de métricas:** son **propuestas**. Cada una se confirma, con su fuente real y el resultado de la comparación manual, en la tarea de la Fase 2 que implementa su recolector.

## Requisitos funcionales

| ID | Requisito | Versión | Viabilidad | Estado |
| --- | --- | --- | --- | --- |
| RF-01 | Dashboard general (Overview) | v0.1 | Alta | ⏳ Tarea 3.5 |
| RF-02 | Monitoreo de CPU | v0.1 | Alta / parcial: sin temperatura | 🔄 Recolector hecho (2.3); vista en la 3.6 |
| RF-03 | Monitoreo de memoria | v0.1 | Alta | ⏳ Tareas 2.4 y 3.6 |
| RF-04 | Monitoreo de almacenamiento | v0.1 | Alta | ⏳ Tareas 2.5 y 3.6 |
| RF-05 | Monitoreo de red | v0.1 | Alta | ⏳ Tareas 2.6 y 3.6 |
| RF-06 | Monitoreo de procesos | v0.1 | Alta / parcial: procesos protegidos | ⏳ Tareas 2.7 y 3.7 |
| RF-07 | Monitoreo de GPU | v0.3 | Media | ⏳ |
| RF-08 | Historial de métricas | v0.1 (básico) | Alta | ✅ Guardado, agregados, retención y consulta (4.1 a 4.5), vista Historial (4.6) y ajustes (4.7) |
| RF-09 | Sistema de alertas | v0.2 | Alta | ⏳ |
| RF-10 | Detección de anomalías | v0.4 | Alta (estadística) | ⏳ |
| RF-11 | Diagnóstico del sistema | v0.4 | Media-alta | ⏳ |
| RF-12 | Exportación CSV/JSON | v0.2 | Alta | ⏳ |
| RF-13 | Configuración | v0.1 (mínima) | Alta | ✅ Intervalo, tema y unidades: backend en la 3.12 (`settings.json`, intervalo en caliente) e interfaz en la 3.9 (vista Configuración, cambios sin reiniciar). Intervalo, retención y tamaño del historial, en la 4.7 |

El detalle de lo que incluye el MVP (v0.1) en cada vista está en PHASE0 §11 ([ADR 0003](adr/0003-alcance-mvp.md)).

### Fuera de alcance

- **Temperatura de CPU:** Windows no la expone sin un driver de kernel, y no se instalará ninguno ([ADR 0002](adr/0002-sin-temperatura-cpu.md)). La UI mostrará «No disponible sin driver». Tampoco se usará WMI `MSAcpi_ThermalZoneTemperature`: mide una zona térmica de ACPI, no la CPU, y requiere permisos de administrador.
- **Temperatura de GPU en este equipo de desarrollo** (Intel Iris Xe): no hay API disponible. La de NVIDIA (NVML) queda fuera hasta tener hardware para probarla.
- **Otros sistemas operativos** distintos de Windows 11.

## Requisitos no funcionales

| ID | Requisito | Criterio medible | Dónde se verifica |
| --- | --- | --- | --- |
| RNF-01 | Bajo consumo | Backend < 1 % de CPU promedio y < 40 MB de RSS a 1 Hz; app completa con la UI visible en Overview < 3 % de CPU; WebView2 < 250 MB de memoria privada ([ADR 0005](adr/0005-objetivos-de-consumo.md)) | Tareas 1.10, 3.5 y 4.8 |
| RNF-02 | Estabilidad | 8 h seguidas sin fallos; variación de RSS < 10 % | Tarea 4.8 |
| RNF-03 | Exactitud | CPU total, RAM usada y red a ±3 puntos porcentuales (o ±5 %) del Administrador de tareas | Comparación manual documentada en [TESTING.md](TESTING.md) |
| RNF-04 | Interfaz fluida | Tabla de procesos con 500 filas a > 50 fps al hacer scroll; sin tráfico IPC con la ventana minimizada | Tareas 3.7 y 3.8 |
| RNF-05 | Funcionamiento local y privacidad | Ningún dato sale del equipo; sin telemetría ni conexiones de red | Revisión de código; capabilities y CSP sin orígenes externos |
| RNF-06 | Mínimo privilegio | Funciona como usuario estándar; nunca pide elevación; sin drivers de kernel | Revisión de código y prueba manual |
| RNF-07 | Manejo de errores | Ningún `panic` por datos del sistema (acceso denegado, unidades que desaparecen): campos parciales con indicador | Pruebas de integración de la Fase 2 |
| RNF-08 | Calidad | `cargo test`, `clippy -D warnings`, `cargo deny` y las pruebas de Angular pasan en el CI | CI en cada PR |
| RNF-09 | Mantenibilidad | Núcleo sin dependencia de Tauri; sin lógica de negocio en `src-tauri` | [ADR 0001](adr/0001-workspace-core-separado.md), revisión de código |
| RNF-10 | Intervalo de muestreo | Mínimo 500 ms, máximo 5 s; por defecto 1 s ([ADR 0006](adr/0006-frecuencias-y-retencion.md)) | Validación en Settings (tarea 3.9) |

## Definición de las métricas

Convenciones para todas las métricas:

- **Tiempo:** cada muestra lleva su marca de tiempo en ms Unix UTC; la zona horaria se aplica solo en la UI.
- **Tasas** (B/s): se calculan como diferencia entre dos lecturas de un contador acumulado dividida entre el tiempo real transcurrido, no entre el intervalo nominal.
- **Unidades:** el backend trabaja siempre en bytes y bytes/s; la conversión a KiB/KB o a bits/s para la red es solo de presentación (D13).
- **Primera muestra:** las métricas que son tasas o porcentajes de uso necesitan dos lecturas. En la primera muestra se marcan como no disponibles, nunca como 0.

### CPU (RF-02)

Definiciones **confirmadas en la tarea 2.3** (`systempulse_core::collect::CpuCollector` y `static_info`). Los contadores PDH son del objeto `Processor Information` y se añaden con `PdhAddEnglishCounterW`. Un contador que no exista en el equipo deja su campo a `null`, nunca a 0.

> **Alcance de la validación:** comprobado solo en el equipo de desarrollo, un Intel Core i7-1255U (híbrido, 4 hilos P + 8 E) con Windows 11 Home build 26300, en inglés. No se generaliza a otros procesadores ni a otras versiones de Windows: el Administrador de tareas puede calcular sus valores de otra forma en otros equipos.

| Métrica | Definición | Fuente | Referencia para comparar |
| --- | --- | --- | --- |
| Uso total (%) | Tiempo no ocioso de todos los procesadores lógicos en el último intervalo, recortado a 0–100 | PDH `(_Total)\% Processor Time`; si PDH no da un valor válido, `GetSystemTimes` (respaldo, tarea 3.10). `totalSource` indica cuál (`pdh` / `systemTimes`) | Administrador de tareas → Rendimiento → CPU, «Uso» |
| Uso por procesador lógico (%) | Lo mismo para cada procesador lógico, ordenado por número de procesador (CPU 0…11) | PDH `(*)\% Processor Time` | Ídem, vista «Procesadores lógicos» (no comparado aún uno a uno) |

**Con batería, huecos en el uso** (visto el 2026-12-14): PDH no puede calcular `% Processor Time` en el 4–8 % de las lecturas (`PDH_CALC_NEGATIVE_DENOMINATOR`, en todas las consultas a la vez y también con el objeto `Processor`), y un núcleo concreto puede pasar segundos sin valor válido. Enchufado: 0 de 300. `GetSystemTimes` no muestra ninguna anomalía en esos instantes. Desde la tarea 3.10 ([ADR 0007](adr/0007-interfaz-fase-3.md)), el **total** se completa con `GetSystemTimes`. Con ambas fuentes válidas, se separan de media 0,6–0,85 puntos enchufado (máximo 2,0). Con batería, la media sube a 0,9–1,75 y hay muestras sueltas de hasta 17 puntos, en las que no se sabe qué fuente acierta. Con batería hubo 0 `null` en 600 lecturas ([TESTING.md](TESTING.md)). El uso **por procesador lógico** no tiene respaldo: esas muestras siguen llegando como `null` (o la lista vacía), según la convención, y la UI debe dibujarlas como huecos, no como 0.
| Frecuencia nominal (MHz), `nominalFreqMhz` | Frecuencia nominal media que Windows asigna a los procesadores. **No refleja el turbo ni el throttling** | PDH `(_Total)\Processor Frequency` | «Velocidad» |
| Frecuencia efectiva **estimada** (MHz), `effectiveFreqMhz` | `% Processor Performance (_Total)` × **media** de las bases por núcleo (1366,7 MHz en este equipo). Sube por encima de la base con turbo y baja por debajo con throttling | PDH `(_Total)\% Processor Performance` + `MaxMhz` | Ninguna en el Administrador de tareas. No contrastada con una herramienta externa |
| Frecuencia base (MHz) | La mayor de las bases por núcleo (en CPU híbridas, la de los P-cores) | `CallNtPowerInformation(ProcessorInformation)` → `MaxMhz` | «Velocidad base» |
| Frecuencia base por núcleo (MHz) | Base de cada procesador lógico: distingue P-cores (1700 MHz) de E-cores (1200 MHz) en el equipo de desarrollo | Ídem | — |
| Modelo, núcleos físicos y lógicos | Datos estáticos del procesador | `sysinfo` (CPUID y `GetLogicalProcessorInformationEx`) | «Núcleos», «Procesadores lógicos» |
| Temperatura | No disponible (ver «Fuera de alcance») | — | — |

**Resultado de la comparación con el Administrador de tareas** (2026-12-13; 7 capturas, 5 con carga sostenida y 2 en reposo; detalle y método en [TESTING.md](TESTING.md)):

| Candidato | Error medio | Error máximo | Dentro de ±3 puntos |
| --- | --- | --- | --- |
| **`% Processor Time`** (elegido) | **1,3 puntos** | **2,6 puntos** | **7/7** |
| `% Processor Utility` (primera versión) | 9,4 puntos | 18 puntos | 1/7 |
| Media de `% Processor Utility` por núcleo | 9,4 puntos | 17,8 puntos | 1/7 |
| **Frecuencia nominal** frente a «Velocidad» | **0,4 %** | **1,2 %** | — |
| Frecuencia efectiva frente a «Velocidad» | 19 % | 30 % | — |

**Por qué hay dos frecuencias:** la «Velocidad» del Administrador de tareas es la nominal: se quedó en 1,35–1,37 GHz en todas las capturas, en reposo y con carga, mientras la estimada iba de 950 a 2200 MHz (media de 1282 MHz con carga, **por debajo** de la base por el límite de potencia del portátil). Copiar solo la nominal ocultaría el turbo y el throttling; mostrar solo la efectiva no coincidiría con el Administrador de tareas. La UI debe rotular cada una por lo que es.

Notas:
- **Historia de las correcciones de la tarea 2.3:**
  1. El uso salía de `% Processor Utility`, porque supuse que el Administrador de tareas lo usa desde Windows 8. En este equipo es falso. `% Processor Utility` escala el tiempo por la frecuencia frente a la base: queda por encima de `% Processor Time` con turbo (hasta 11 puntos en la primera medición) y por debajo cuando la CPU baja de su base (hasta 18 puntos con carga sostenida). El Administrador de tareas sigue a `% Processor Time` en ambos casos.
  2. La velocidad se calculaba con la base **mayor** (1700 MHz) y salía un ~25 % alta. `% Processor Performance (_Total)` es la media del rendimiento de cada procesador respecto a **su propia** base, así que se multiplica por la **media** de las bases.
  3. La base por núcleo salía de PDH `Processor Frequency`, que **no es fija**: Windows la baja a ratos (P-cores a 1457 MHz durante unos segundos). Ahora sale de `MaxMhz`, que no cambia. El registro (`~MHz` = 2611 en todos) tampoco sirve.
- La frecuencia efectiva es una **estimación**: solo puede presentarse como indicio de turbo o throttling, nunca como medida exacta del reloj ni como medida térmica.
- El recolector toma una primera muestra de PDH al crearse, así que su primera llamada ya tiene valores.
### Memoria (RF-03)

Definiciones **confirmadas en la tarea 2.4** (`systempulse_core::collect::MemoryCollector`). Validadas en el equipo de desarrollo (i7-1255U, 16 GB, Windows 11 Home 26300); no se generalizan a otros equipos.

| Métrica | Definición | Fuente | Referencia para comparar |
| --- | --- | --- | --- |
| Total (bytes) | Memoria física utilizable por Windows (15,73 GB de 16 GB instalados: el resto lo reserva el hardware) | `GetPerformanceInfo` → `PhysicalTotal` | Administrador de tareas: «En uso» + «Disponible» |
| Disponible (bytes) | Memoria que se puede asignar sin paginar: listas *standby*, libre y a cero | `GetPerformanceInfo` → `PhysicalAvailable` | «Disponible» |
| Usada (bytes) | Total − disponible | Calculada | «En uso», con una diferencia conocida: ver nota |
| Uso (%) | Usada / total × 100 | Calculada en la UI | Porcentaje de la gráfica de memoria |
| Memoria comprometida, usada y límite (bytes) | *Commit charge* y su límite (RAM + archivos de paginación) | `GetPerformanceInfo` → `CommitTotal`, `CommitLimit` | «Confirmada» (por ejemplo, 17,2/24,7 GB) |
| Archivo de paginación, usado y tamaño (bytes) | Suma de todos los archivos de paginación. `null` si no se pudo leer; 0 si no hay ninguno | `EnumPageFilesW` | Configuración de memoria virtual; WMI `Win32_PageFileUsage` |

**Por qué no `sysinfo`:** su *swap* en Windows es `CommitTotal − PhysicalTotal`, es decir, memoria comprometida que no cabe en la RAM, **no** el uso del archivo de paginación. En el equipo de desarrollo daba 1,54/9,00 GB, frente a 0,11/9,00 GB reales (`EnumPageFilesW` y WMI coinciden). Total y disponible serían los mismos (sysinfo usa `GlobalMemoryStatusEx`), pero `GetPerformanceInfo` los da en la misma llamada que el commit.

**Validación automática** (`scripts/memory-compare.ps1`, 10 rondas; detalle en [TESTING.md](TESTING.md)):

| Métrica | Referencia independiente | Diferencia máxima |
| --- | --- | --- |
| Total | WMI `Win32_ComputerSystem.TotalPhysicalMemory` | 0 |
| Disponible | PDH `\Memory\Available Bytes` | 46 MB (el sistema cambia entre las dos lecturas) |
| Comprometida | PDH `\Memory\Committed Bytes` | 46 MB (ídem) |
| Límite de commit | PDH `\Memory\Commit Limit` | 0 |
| Paginación usada / tamaño | WMI `Win32_PageFileUsage` | 0,4 MB / 0 |

Notas:
- **«En uso» del Administrador de tareas:** su barra de composición separa «En uso», «Modificada», «En espera» y «Libre», así que su «En uso» no cuenta la lista *modificada* (páginas que hay que escribir a disco antes de reutilizarlas). `used_bytes` sí la incluye, porque esas páginas tampoco están disponibles. En este equipo la lista modificada ronda los 70 MB (< 0,5 % de la RAM), dentro del redondeo a 0,1 GB del Administrador de tareas. Si alguna vez importa, se puede añadir como campo aparte con PDH `\Memory\Modified Page List Bytes`.
- **Sin comparación visual con el Administrador de tareas:** las fuentes de referencia son las mismas cantidades del sistema que él muestra (PDH y WMI), y la comparación es automática. Queda pendiente un vistazo manual opcional, que no bloquea la tarea.
### Almacenamiento (RF-04)

Definiciones **confirmadas en la tarea 2.5** (`systempulse_core::collect::DiskCollector`, sobre `sysinfo` `Disks`). Validadas en el equipo de desarrollo (un SSD NVMe de 512 GB, volumen C:, Windows 11 Home 26300); no se generalizan a otros equipos.

| Métrica | Definición | Fuente | Referencia para comparar |
| --- | --- | --- | --- |
| Unidades | Volúmenes **fijos o extraíbles con punto de montaje**, con `id` (= punto de montaje sin la barra final, `C:`), etiqueta y sistema de archivos. Sin unidades de red ni particiones sin letra (recuperación, EFI) | `FindFirstVolumeW`, `GetVolumePathNamesForVolumeNameW`, `GetDriveTypeW`, `GetVolumeInformationW` | Explorador de archivos |
| Tipo | `removable` si la unidad es extraíble (manda sobre la tecnología); si no, `ssd` o `hdd` según la *seek penalty* del dispositivo; `unknown` si no se sabe | `GetDriveTypeW` + `IOCTL_STORAGE_QUERY_PROPERTY` | Administrador de tareas → Disco («SSD (NVMe)») |
| Capacidad y libre (bytes) | Del volumen. Libre = disponible para el usuario actual (respeta cuotas, como el Explorador). `null` si no se pudo leer | `GetDiskFreeSpaceExW` | Propiedades de la unidad; WMI `Win32_LogicalDisk` |
| Lectura y escritura (B/s) | Tasa **por volumen** en el último intervalo, a partir de los bytes acumulados. `null` en la primera muestra de un volumen o si el contador retrocede | `IOCTL_DISK_PERFORMANCE` (sin administrador) → `rate_per_sec` | PDH `LogicalDisk(<letra>)\Disk Read/Write Bytes/sec` |

**Decisión: E/S por volumen, no por disco físico.** El modelo es por volumen (letra), y el Administrador de tareas muestra discos físicos («Disco 0 (C:)»). Con un volumen por disco, como en este equipo, coinciden. Con varios volúmenes en un disco, la suma de los volúmenes es la del disco físico. Si la vista de la Fase 3 necesita el disco físico, se puede añadir con PDH `PhysicalDisk`.

**Validación automática** (`scripts/disk-compare.ps1` y la prueba de integración; detalle en [TESTING.md](TESTING.md)):

| Comprobación | Resultado |
| --- | --- |
| Escritura de 1 GB en `%TEMP%` (criterio de aceptación de la 2.5) | Aparece en C: y solo en C:: 1033 MB según SystemPulse |
| Total escrito frente a PDH `LogicalDisk(C:)` | 1033 frente a 1012 MB (2,1 %) |
| Segundo a segundo, `IOCTL_DISK_PERFORMANCE` frente a PDH (medición previa) | < 1 % en cada segundo |
| Capacidad frente a WMI | Idéntica |
| Libre frente a WMI | 0,1 MB |

Las unidades extraíbles aparecen y desaparecen: la lista se reconstruye en cada muestra, sin errores. Un volumen nuevo empieza sin tasas y uno que se quita deja de listarse y se olvida su estado (probado con lecturas simuladas en pruebas unitarias). Probado también con un pendrive USB real el 2026-12-14: aparece al segundo de montarlo, con sus tasas al ciclo siguiente, y desaparece al quitarlo, sin fallos (ver `docs/TESTING.md`).

### Red (RF-05)

Definiciones **confirmadas en la tarea 2.6** (`systempulse_core::collect::NetworkCollector`, sobre `GetIfTable2`). Validadas en el equipo de desarrollo (Wi-Fi Realtek RTL8852BE, Windows 11 Home 26300); no se generalizan a otros equipos.

| Métrica | Definición | Fuente | Referencia para comparar |
| --- | --- | --- | --- |
| Interfaces | Las que Windows marca como **de hardware** (`HardwareInterface`), que no son filtros NDIS ni loopback y están **activas** (`OperStatus = Up`). `id` = GUID de la interfaz (no cambia al renombrarla); `name` = nombre visible (`Wi-Fi`); `adapter` = fabricante y modelo | `GetIfTable2` → `MIB_IF_ROW2` | Administrador de tareas → Wi-Fi/Ethernet; `Get-NetAdapter` |
| Recepción y envío (B/s) | Tasa en el último intervalo a partir de los totales. `null` en la primera muestra de una interfaz o si el contador retrocede | `InOctets`, `OutOctets` → `rate_per_sec` | «Recibir» y «Enviar»; PDH `Network Interface\Bytes Received/Sent/sec`. **El Administrador de tareas los muestra en bits/s**: la UI multiplicará por 8 |
| Totales (bytes) | Recibidos y enviados desde que arrancó el sistema o se activó la interfaz | `InOctets`, `OutOctets` (64 bits) | `Get-NetAdapterStatistics` |

**Filtro de interfaces virtuales:** sin listas de nombres. En el equipo de desarrollo hay 15 adaptadores (WAN Miniport, Wi-Fi Direct, Teredo, 6to4, Kernel Debug…) y solo la Wi-Fi pasa el filtro. Tres miniport WAN están `Up`, así que el estado no basta: hace falta `HardwareInterface`. Hyper-V (`vEthernet`) y las VPN no son de hardware según Windows; no se han podido probar porque este equipo no los tiene (Windows 11 Home, sin Hyper-V).

**Por qué no `sysinfo` `Networks`:** su filtro es heurístico (velocidad de enlace, MAC y GUID único) y dejaría pasar adaptadores virtuales con MAC, e identifica las interfaces por su alias, que el usuario puede renombrar. Compilaría los mismos módulos de `windows` (más WinSock).

**Validación automática** (`scripts/network-compare.ps1` y la prueba de integración; detalle en [TESTING.md](TESTING.md)):

| Comprobación | Resultado |
| --- | --- |
| Interfaces listadas = de hardware y `Up` según `Get-NetAdapter` | 1 de 15 ✅ |
| Totales frente a `Get-NetAdapterStatistics` | 0 KB de diferencia ✅ |
| Tráfico de prueba (pings al router, ~11,5 MB por sentido): aparece en la interfaz activa (criterio de aceptación de la 2.6) | 14,4 MB recibidos, 12,9 MB enviados ✅ |
| Recibido y enviado en la ventana frente a PDH `Network Interface` | 2,1 % y 1,7 % ✅ |

### Procesos (RF-06)

Definiciones **confirmadas en la tarea 2.7** (`systempulse_core::collect::ProcessCollector` y `process_detail`). Validadas en el equipo de desarrollo (i7-1255U, 12 procesadores lógicos, Windows 11 Home 26300); no se generalizan a otros equipos.

| Métrica | Definición | Fuente | Referencia para comparar |
| --- | --- | --- | --- |
| Nombre y PID | Nombre del ejecutable (`chrome.exe`). No se lista el *System Idle Process* (PID 0): su «CPU» es el tiempo libre | `NtQuerySystemInformation(SystemProcessInformation)` | Administrador de tareas → Detalles; `Get-Process` |
| CPU (%) | Tiempo de CPU (usuario + núcleo) en el último intervalo **dividido entre los procesadores lógicos activos** (`GetActiveProcessorCount`), de 0 a 100: un hilo ocupado son 8,3 % con 12. `null` en la primera muestra de un proceso. La lectura anterior se guarda por (PID, hora de creación): un PID reutilizado no hereda el tiempo del proceso anterior | Ídem → `rate_per_sec` | Columna «CPU»; PDH `Process V2\% Processor Time` ÷ procesadores lógicos |
| Memoria (bytes) | **Conjunto de trabajo privado**: memoria física que solo usa ese proceso, sin las DLL compartidas. Es la columna «Memoria» del Administrador de tareas | Ídem | PDH `Process V2\Working Set - Private` |
| Detalle | Ruta, usuario (sin dominio), hora de inicio y proceso padre, **solo bajo demanda** (`process_detail(pid)`). El padre solo se muestra si sigue vivo y es más antiguo que el hijo (si no, su PID puede ser ya de otro proceso) | Hora y padre: la misma tabla. Ruta y usuario: `OpenProcess` con `PROCESS_QUERY_LIMITED_INFORMATION` → `QueryFullProcessImageNameW` y el token (`LookupAccountSidW`) | Propiedades del proceso |

**Por qué no `sysinfo`:** abre cada proceso para leer su CPU y su memoria. Sin elevación, en el equipo de desarrollo fallaba con 173 de 310 procesos (servicios de SYSTEM y de otras cuentas), que quedaban con CPU 0 y memoria 0: la suma del CPU de los procesos daba 1–10 % con el total en 8–34 %. Además mide el *working set* completo, no el privado. `NtQuerySystemInformation` lee todos los procesos en una llamada (~3 ms frente a 10–30 ms), sin abrir ninguno; es lo que usan el Administrador de tareas y Process Explorer.

**Riesgo asumido:** `winternl.h` documenta la estructura, pero la hora de creación, los tiempos de CPU y el conjunto de trabajo privado están en su bloque `Reserved1`, cuya disposición no ha cambiado desde Windows Vista. Las pruebas de `collect/ntproc.rs` la comprueban en cada ejecución contra APIs documentadas para el propio proceso (`GetProcessTimes`: hora de creación idéntica y tiempo de CPU entre dos lecturas; `GetProcessMemoryInfo`: conjunto de trabajo privado). Si Windows la cambiara, fallarían.

**Acceso denegado (R5):** la lista no abre ningún proceso, así que todos tienen CPU y memoria. El detalle sí: sin elevación, Windows niega la ruta y el usuario de los servicios de otras cuentas y de los procesos protegidos (aquí, 166 de ~300). Esos campos llegan como `null` y `partial = true`, sin `panic` y sin pedir elevación. La hora de inicio y el padre siempre están.

**Validación automática** (`scripts/process-compare.ps1` y las pruebas; detalle en [TESTING.md](TESTING.md)):

| Comprobación | Resultado |
| --- | --- |
| Suma del CPU de los procesos frente al CPU total (criterio de aceptación: ±10 puntos) | Diferencia media 0,5–5,3 puntos, máxima 8,2 ✅ |
| CPU de un proceso con un hilo ocupado frente a PDH `Process V2` | 8,34–8,46 % frente a 8,29–8,34 % (un hilo = 8,33 %) ✅ |
| Conjunto de trabajo privado de los 15 procesos con más memoria frente a PDH | Diferencia máxima 0,3 MB ✅ |
| Número de procesos frente a `Get-Process` | 2–3 de diferencia (los que nacen y mueren entre lecturas) ✅ |
| Detalle de todos los procesos | Sin errores; 166 incompletos (servicios y protegidos) |

La suma queda siempre algo por debajo del total: el tiempo de las interrupciones y DPC (la fila «Interrupciones del sistema» del Administrador de tareas) no es de ningún proceso, y el de los procesos que terminan dentro del intervalo se pierde.

## Trazabilidad

| Requisito | Decisión o riesgo relacionado |
| --- | --- |
| RF-02 temperatura | D2, ADR 0002, R2 |
| RF-02 frecuencia | R3 |
| RF-02 a RF-06, exactitud | R4, RNF-03 |
| RF-06 acceso denegado | R5, RNF-06, RNF-07 |
| RF-07 GPU | R6 |
| RF-08 historial | R8, [DATABASE.md](DATABASE.md) |
| RNF-01 consumo | D5, R1 |
| PDH en Windows en otros idiomas | R9: `PdhAddEnglishCounterW`; verificado con Windows en es-MX el 2026-12-14 ([TESTING.md](TESTING.md), «PDH con Windows en es-MX») |
