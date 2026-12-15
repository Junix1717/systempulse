# ADR 0007 — Decisiones de interfaz de la Fase 3 y respaldo del uso de CPU

- **Estado:** Aceptada
- **Fecha:** 2026-12-14
- **Decisiones de Fase 0:** D7, D8, D9 y D13 ([PHASE0.md §13](../PHASE0.md)); riesgos R1 y R4
- **Plan:** [PHASE3.md](../PHASE3.md) §2 y §9

## Contexto

La Fase 3 construye la interfaz. Antes de empezar hacía falta decidir cuatro cuestiones que PHASE0 dejó abiertas para esta fase: componente de gráficos, barra de título, idioma y unidades por defecto. Además, el cierre de la Fase 2 encontró que, con batería, PDH no da un uso de CPU válido en el 4–8 % de las lecturas ([TESTING.md](../TESTING.md), «Hallazgo: uso de CPU no válido con batería»). El usuario pidió evaluar `GetSystemTimes` como respaldo, sin sustituir a PDH.

## Decisión

| Tema | Decisión | Motivo |
| --- | --- | --- |
| **D7** Gráficos | **Envoltorio propio de ECharts** con importación modular. Sparklines y gauge en **SVG propio**, sin ECharts | Control directo de `setOption`, `resize` y `dispose`, y una dependencia menos que `ngx-echarts`. Varias instancias de ECharts por pantalla cuestan memoria de WebView2 (R1) |
| **D8** Barra de título | **Nativa de Windows en el MVP**, con el tema claro u oscuro sincronizado | Una barra propia obliga a reimplementar arrastre, botones, doble clic y los *snap layouts* de Windows 11. Se puede revisar en la Fase 6 |
| **D9** Idioma | **Español**, con los textos agrupados por vista para poder traducirlos después. Sin i18n en el MVP | Montar i18n completo ahora duplica el trabajo de cada vista |
| **D13** Unidades por defecto | **Como el Administrador de tareas:** memoria y disco en unidades binarias rotuladas «GB»/«MB» (1 GB = 1024³ B) y red en **bits/s**. Configurables en Settings | Las cifras se pueden comparar a simple vista con el Administrador de tareas (R4) |
| Respaldo del uso de CPU | **`GetSystemTimes` como respaldo del uso total** cuando PDH no da un valor válido; PDH sigue siendo la fuente principal. Se lee en todos los ciclos para cubrir el mismo intervalo. Campo nuevo `CpuMetrics.total_source` (`pdh` / `systemTimes` / `null`) | Elimina la mayoría de los huecos del uso total con batería sin cambiar la métrica validada. El campo hace visible qué fuente se usó (regla 8) |

## Consecuencias

**Positivas**

- Las tareas 3.1–3.9 tienen criterios de diseño concretos.
- Los valores en pantalla se pueden comparar directamente con el Administrador de tareas.
- El gráfico de CPU total casi no tendrá huecos con batería, y la UI sabe cuándo un valor viene del respaldo.

**Negativas / costes**

- La barra nativa da un aspecto menos «de app especializada».
- Traducir la interfaz más adelante requerirá extraer los textos, aunque estén agrupados.
- Las unidades binarias rotuladas «GB» siguen la convención de Windows, no la de IEC (GiB). Se explica en Settings.
- `GetSystemTimes` solo da el total: el uso por núcleo sigue teniendo huecos con batería. No mide exactamente lo mismo que PDH: la diferencia se mide en la tarea 3.10. Con más de 64 procesadores lógicos, su comportamiento no se ha verificado.
