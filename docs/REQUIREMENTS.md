# Requisitos de SystemPulse

_Última actualización: 2026-12-13 (tarea 1.9, versión inicial)._

Este documento reúne los requisitos del sistema y, sobre todo, **define con precisión cada métrica**: qué significa, de dónde sale y cómo se comprueba. Es la referencia cuando un valor de SystemPulse no coincide con el del Administrador de tareas (riesgo R4 de PHASE0).

Fuentes: [BRIEF.md](BRIEF.md) §3–§4 (requisitos del usuario) y [PHASE0.md](PHASE0.md) §1 (viabilidad) y §11 (alcance del MVP). Si este documento y esos se contradicen, prevalecen ellos y se corrige este.

**Estado de las definiciones de métricas:** son **propuestas**. Cada una se confirma, con su fuente real y el resultado de la comparación manual, en la tarea de la Fase 2 que implementa su recolector.

## Requisitos funcionales

| ID | Requisito | Versión | Viabilidad | Estado |
| --- | --- | --- | --- | --- |
| RF-01 | Dashboard general (Overview) | v0.1 | Alta | ⏳ Tarea 3.5 |
| RF-02 | Monitoreo de CPU | v0.1 | Alta / parcial: sin temperatura | ⏳ Tareas 2.3 y 3.6 |
| RF-03 | Monitoreo de memoria | v0.1 | Alta | ⏳ Tareas 2.4 y 3.6 |
| RF-04 | Monitoreo de almacenamiento | v0.1 | Alta | ⏳ Tareas 2.5 y 3.6 |
| RF-05 | Monitoreo de red | v0.1 | Alta | ⏳ Tareas 2.6 y 3.6 |
| RF-06 | Monitoreo de procesos | v0.1 | Alta / parcial: procesos protegidos | ⏳ Tareas 2.7 y 3.7 |
| RF-07 | Monitoreo de GPU | v0.3 | Media | ⏳ |
| RF-08 | Historial de métricas | v0.1 (básico) | Alta | ⏳ Fase 4 |
| RF-09 | Sistema de alertas | v0.2 | Alta | ⏳ |
| RF-10 | Detección de anomalías | v0.4 | Alta (estadística) | ⏳ |
| RF-11 | Diagnóstico del sistema | v0.4 | Media-alta | ⏳ |
| RF-12 | Exportación CSV/JSON | v0.2 | Alta | ⏳ |
| RF-13 | Configuración | v0.1 (mínima) | Alta | ⏳ Tareas 3.9 y 4.7 |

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
| RNF-10 | Intervalo de muestreo | Mínimo 500 ms; por defecto 1 s | Validación en Settings (tarea 3.9) |

## Definición de las métricas

Convenciones para todas las métricas:

- **Tiempo:** cada muestra lleva su marca de tiempo en ms Unix UTC; la zona horaria se aplica solo en la UI.
- **Tasas** (B/s): se calculan como diferencia entre dos lecturas de un contador acumulado dividida entre el tiempo real transcurrido, no entre el intervalo nominal.
- **Unidades:** el backend trabaja siempre en bytes y bytes/s; la conversión a KiB/KB o a bits/s para la red es solo de presentación (D13).
- **Primera muestra:** las métricas que son tasas o porcentajes de uso necesitan dos lecturas. En la primera muestra se marcan como no disponibles, nunca como 0.

### CPU (RF-02)

| Métrica | Definición propuesta | Fuente propuesta | Referencia para comparar |
| --- | --- | --- | --- |
| Uso total (%) | Porcentaje de tiempo no ocioso de todos los procesadores lógicos durante el último intervalo | `sysinfo` | Administrador de tareas → Rendimiento → CPU, «Uso» |
| Uso por núcleo (%) | Lo mismo para cada procesador lógico (12 en el equipo de desarrollo: 4 hilos de P-cores y 8 E-cores) | `sysinfo` | Ídem, vista «Procesadores lógicos» |
| Frecuencia efectiva (MHz) | `% Processor Performance` × frecuencia base. Puede superar el 100 % con turbo | PDH `\Processor Information(_Total)\% Processor Performance` con `PdhAddEnglishCounterW` | «Velocidad» del Administrador de tareas |
| Modelo, núcleos físicos y lógicos, frecuencia base | Datos estáticos del procesador | `sysinfo` | «Velocidad base», «Núcleos», «Procesadores lógicos» |
| Temperatura | No disponible (ver «Fuera de alcance») | — | — |

Notas:
- `sysinfo` devuelve en Windows la frecuencia **base**, no la actual (R3). Por eso la frecuencia efectiva sale de PDH.
- La frecuencia efectiva solo puede presentarse como **indicio** de throttling, nunca como medida térmica.
- En la CPU híbrida del equipo de desarrollo, P-cores y E-cores tienen frecuencias y cargas muy distintas. Si es posible distinguirlos se investigará en la tarea 2.3, sin prometerlo.

### Memoria (RF-03)

| Métrica | Definición propuesta | Fuente propuesta | Referencia para comparar |
| --- | --- | --- | --- |
| Total (bytes) | Memoria física utilizable por Windows | `sysinfo` | «En uso» + «Disponible» del Administrador de tareas |
| Disponible (bytes) | Memoria que se puede asignar sin paginar (incluye la lista *standby*) | `sysinfo` | «Disponible» |
| Usada (bytes) | Total − disponible | Calculada | «En uso». Puede diferir un poco: se medirá la diferencia en la tarea 2.4 |
| Uso (%) | Usada / total × 100 | Calculada | Porcentaje de la gráfica de memoria |
| Commit (bytes) | Memoria virtual comprometida, usada y límite | `GetPerformanceInfo` | «Confirmada» (por ejemplo, 9,1/18,6 GB) |
| Archivo de paginación (bytes) | Tamaño usado y total del pagefile | `sysinfo` (lo llama *swap*) | Configuración de memoria virtual |

Nota: el *swap* de `sysinfo` en Windows es el pagefile y **no** equivale a la memoria comprometida. Por eso el commit sale de `GetPerformanceInfo`.

### Almacenamiento (RF-04)

| Métrica | Definición propuesta | Fuente propuesta | Referencia para comparar |
| --- | --- | --- | --- |
| Unidades | Volúmenes montados con letra, etiqueta, sistema de archivos y tipo (SSD, HDD o extraíble) | `sysinfo` `Disks` | Explorador de archivos |
| Capacidad, usado y libre (bytes) | Del volumen | `sysinfo` `Disks` | Propiedades de la unidad |
| Lectura y escritura (B/s) | Tasa de E/S. Pendiente de decidir si es por volumen o por disco físico | `sysinfo` `Disk::usage()` o PDH `PhysicalDisk` | Administrador de tareas → Disco, o Monitor de recursos |

Las unidades extraíbles y de red aparecen y desaparecen: la lista se reconstruye en cada muestra, sin errores. En el equipo de desarrollo se probará con un pendrive USB.

### Red (RF-05)

| Métrica | Definición propuesta | Fuente propuesta | Referencia para comparar |
| --- | --- | --- | --- |
| Interfaces | Adaptadores activos, **excluyendo** los virtuales (Hyper-V, VPN, loopback). El filtro se documentará en la tarea 2.6 | `sysinfo` `Networks` | Administrador de tareas → Wi-Fi/Ethernet |
| Recepción y envío (B/s) | Tasa a partir de los contadores acumulados | `sysinfo` `Networks` | «Recibir» y «Enviar» (el Administrador de tareas los muestra en bits/s) |
| Totales (bytes) | Bytes recibidos y enviados desde el arranque del sistema | `sysinfo` `Networks` | Estado del adaptador en Windows |

### Procesos (RF-06)

| Métrica | Definición propuesta | Fuente propuesta | Referencia para comparar |
| --- | --- | --- | --- |
| Nombre y PID | Identificación del proceso | `sysinfo` `Processes` | Administrador de tareas → Detalles |
| CPU (%) | Uso del proceso **dividido entre el número de procesadores lógicos**, para que el total sume como máximo 100 %. `sysinfo` lo da por núcleo (puede llegar a 1.200 % con 12 hilos) | `sysinfo`, normalizado | Columna «CPU» |
| Memoria (bytes) | Pendiente de decidir en la tarea 2.7 entre *working set* y memoria privada | `sysinfo` | Columna «Memoria» (conjunto de trabajo privado) |
| Detalle | Ruta, usuario, hora de inicio y proceso padre, **solo bajo demanda** | `sysinfo` | Propiedades del proceso |

Los procesos protegidos o de SYSTEM niegan parte de la información a un usuario estándar (R5): se muestran los campos disponibles con un indicador, sin `panic` y sin pedir elevación.

Criterio de coherencia (tarea 2.7): la suma del CPU de todos los procesos ≈ CPU total (±10 %).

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
| PDH en Windows en otros idiomas | R9: se prueba con Windows en es-MX antes de cerrar la Fase 2 |
