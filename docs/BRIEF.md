# SystemPulse — System Resource Monitor

## 1. Contexto del proyecto

Quiero desarrollar una aplicación de escritorio llamada **SystemPulse**, orientada al monitoreo, análisis y diagnóstico de los recursos de una computadora.

La aplicación debe ofrecer una alternativa moderna al administrador de tareas de Windows, incorporando funcionalidades de monitoreo en tiempo real, almacenamiento histórico, detección de anomalías y generación de diagnósticos.

El proyecto tiene dos propósitos principales:

- Desarrollar una aplicación funcional que pueda utilizar personalmente y presentar en mi portafolio profesional.
- Aprender Rust, programación de sistemas, concurrencia, arquitectura de software y optimización de recursos durante el desarrollo.

## 2. Stack tecnológico propuesto

- **Backend:** Rust.
- **Frontend:** Angular y TypeScript.
- **Framework de escritorio:** Tauri.
- **Base de datos local:** SQLite.
- **Visualización de datos:** Apache ECharts.
- **Control de versiones:** Git y GitHub.
- **Sistema operativo objetivo inicial:** Windows 11.

Puedes proponer librerías adicionales o alternativas cuando exista una justificación técnica, pero debes consultar conmigo antes de modificar el stack principal.

## 3. Requisitos funcionales

### RF-01 — Dashboard general

Mostrar el estado actual de los principales recursos del sistema mediante una interfaz moderna, intuitiva y dinámica.

### RF-02 — Monitoreo de CPU

- Porcentaje de utilización total.
- Utilización por núcleo.
- Frecuencia del procesador.
- Información del procesador.
- Gráficos en tiempo real.

### RF-03 — Monitoreo de memoria

- Memoria RAM total.
- Memoria utilizada y disponible.
- Porcentaje de utilización.
- Memoria virtual.
- Evolución del consumo.

### RF-04 — Monitoreo de almacenamiento

- Unidades de almacenamiento disponibles.
- Capacidad total, utilizada y libre.
- Velocidad de lectura y escritura.
- Identificación de unidades.

### RF-05 — Monitoreo de red

- Interfaces de red.
- Velocidad de descarga y subida.
- Cantidad de datos enviados y recibidos.
- Historial de actividad.

### RF-06 — Monitoreo de procesos

- Listado de procesos activos.
- Nombre y PID.
- Consumo de CPU y memoria.
- Búsqueda, filtros y ordenamiento.
- Información detallada de cada proceso.

### RF-07 — Monitoreo de GPU

- Utilización de GPU.
- Memoria gráfica.
- Temperatura, cuando esté disponible.
- Información del adaptador gráfico.

Esta funcionalidad estará sujeta a la compatibilidad del hardware y las APIs disponibles.

### RF-08 — Historial de métricas

- Almacenamiento persistente en SQLite.
- Consultas por intervalos de tiempo.
- Visualización de tendencias.
- Estadísticas de consumo.
- Políticas de retención y limpieza de registros.

### RF-09 — Sistema de alertas

- Umbrales configurables.
- Alertas por consumo elevado de CPU y RAM.
- Alertas por almacenamiento insuficiente.
- Alertas por actividad prolongada.
- Historial de alertas.

### RF-10 — Detección de anomalías

Identificar comportamientos que se desvíen de los patrones habituales del sistema.

Inicialmente, utilizar métodos estadísticos y reglas deterministas. Evaluar posteriormente la incorporación de machine learning.

### RF-11 — Diagnóstico del sistema

Generar explicaciones comprensibles sobre posibles problemas de rendimiento, utilizando las métricas recopiladas como evidencia.

Los diagnósticos deben distinguir entre observaciones confirmadas y posibles causas.

### RF-12 — Exportación de información

Permitir exportar métricas, estadísticas y reportes en formatos CSV y JSON.

### RF-13 — Configuración

- Frecuencia de actualización.
- Intervalo de almacenamiento.
- Umbrales de alertas.
- Retención de datos.
- Preferencias visuales.
- Unidades de medida.

## 4. Requisitos no funcionales

- Bajo consumo de CPU y memoria.
- Interfaz responsiva y fluida.
- Arquitectura modular y mantenible.
- Separación clara de responsabilidades.
- Procesamiento concurrente cuando sea conveniente.
- Manejo adecuado de errores.
- Pruebas automatizadas.
- Documentación técnica.
- Funcionamiento completamente local.
- Privacidad de los datos recopilados.
- Principio de mínimo privilegio.
- Posibilidad de ampliar funcionalidades en el futuro.

La aplicación no debe convertirse en una fuente significativa de consumo de recursos mientras monitorea el sistema.

## 5. Diseño de interfaz

Quiero una interfaz moderna y profesional, inspirada en aplicaciones de monitoreo de hardware y dashboards de análisis de datos.

La navegación principal deberá incluir:

- Overview.
- CPU.
- Memory.
- GPU.
- Storage.
- Network.
- Processes.
- History.
- Diagnostics.
- Alerts.
- Settings.

La interfaz debe incluir gráficos dinámicos, tarjetas de métricas, tablas interactivas, modo oscuro y modo claro.

Evitar diseños genéricos que parezcan una página web convencional. Debe sentirse como una aplicación de escritorio especializada.

## 6. Plan de desarrollo propuesto

### Fase 0 — Investigación y planificación

- Evaluar la viabilidad técnica.
- Investigar las APIs y librerías disponibles.
- Identificar limitaciones de Windows y del hardware.
- Definir la arquitectura.
- Diseñar los modelos de datos.
- Establecer criterios de aceptación.
- Preparar el roadmap.

### Fase 1 — Configuración del entorno

- Verificar dependencias.
- Inicializar Git.
- Configurar Rust, Tauri y Angular.
- Establecer la estructura de directorios.
- Configurar herramientas de calidad de código.
- Verificar la comunicación entre frontend y backend.

### Fase 2 — Motor de recopilación de métricas

- Implementar recolectores de CPU.
- Implementar recolectores de memoria.
- Implementar recolectores de almacenamiento.
- Implementar recolectores de red.
- Implementar recolectores de procesos.
- Diseñar un mecanismo eficiente de actualización periódica.
- Implementar pruebas.

### Fase 3 — Interfaz y monitoreo en tiempo real

- Implementar el sistema de navegación.
- Crear componentes reutilizables.
- Desarrollar el dashboard principal.
- Integrar gráficos en tiempo real.
- Implementar las vistas individuales de recursos.
- Conectar la interfaz con el backend.

### Fase 4 — Persistencia e historial

- Integrar SQLite.
- Diseñar el esquema de almacenamiento.
- Registrar métricas periódicamente.
- Implementar consultas históricas.
- Implementar políticas de retención.
- Desarrollar gráficos históricos.

### Fase 5 — Funcionalidades avanzadas

- Sistema de alertas.
- Detección de anomalías.
- Diagnósticos.
- Exportación de reportes.
- Monitoreo de GPU y sensores compatibles.

### Fase 6 — Optimización y calidad

- Medir el consumo de recursos de SystemPulse.
- Identificar cuellos de botella.
- Optimizar consultas y almacenamiento.
- Revisar concurrencia y seguridad.
- Realizar pruebas de integración.
- Evaluar estabilidad durante periodos prolongados.

### Fase 7 — Distribución

- Generar un instalador para Windows.
- Completar documentación.
- Preparar capturas de pantalla.
- Elaborar un README profesional.
- Preparar una primera versión estable.

## 7. Metodología de trabajo

Actúa como un ingeniero de software sénior, arquitecto de sistemas y mentor técnico.

Quiero participar activamente en el desarrollo y comprender las decisiones tomadas.

Sigue estas reglas:

1. No implementes todo el proyecto de una sola vez.
2. Divide cada fase en tareas pequeñas y verificables.
3. Explica las decisiones técnicas importantes.
4. Justifica la incorporación de nuevas dependencias.
5. Prioriza código mantenible sobre soluciones innecesariamente complejas.
6. Ejecuta pruebas después de implementar funcionalidades.
7. No utilices datos simulados como sustituto permanente de métricas reales.
8. No ocultes errores ni limitaciones técnicas.
9. No realices cambios arquitectónicos importantes sin consultarme.
10. No avances a la siguiente fase sin mi aprobación.
11. No elimines archivos ni sobrescribas cambios existentes sin autorización.
12. Propón commits descriptivos al finalizar tareas relevantes.
13. Mantén actualizada la documentación del proyecto.
14. Explícame los conceptos de Rust que sean relevantes para cada implementación.

## 8. Documentación del proyecto

Propón y mantén los siguientes archivos:

- `README.md`: descripción general e instrucciones de instalación.
- `CLAUDE.md`: instrucciones permanentes para el agente de desarrollo.
- `docs/REQUIREMENTS.md`: requisitos del sistema.
- `docs/ARCHITECTURE.md`: arquitectura y decisiones técnicas.
- `docs/ROADMAP.md`: fases, tareas y progreso.
- `docs/DATABASE.md`: diseño de almacenamiento.
- `docs/TESTING.md`: estrategia de pruebas.
- `CHANGELOG.md`: registro de cambios.

## 9. Primera tarea

Por el momento, no escribas código ni instales dependencias.

Quiero que realices exclusivamente la Fase 0.

Presenta:

1. Análisis de viabilidad técnica.
2. Evaluación del stack tecnológico.
3. Librerías recomendadas y justificación.
4. Arquitectura propuesta.
5. Diagrama de componentes.
6. Estructura de directorios.
7. Flujo de recopilación y visualización de métricas.
8. Estrategia de concurrencia.
9. Estrategia de almacenamiento.
10. Riesgos y limitaciones técnicas.
11. Alcance exacto del MVP.
12. Roadmap detallado con tareas, dependencias y criterios de aceptación.
13. Preguntas o decisiones pendientes que debamos resolver.

Cuestiona mis propuestas cuando encuentres alternativas técnicamente superiores.

Una vez presentado el análisis, espera mi aprobación antes de iniciar la implementación.