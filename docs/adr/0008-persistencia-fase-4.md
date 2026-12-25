# ADR 0008 — Persistencia e historial de la Fase 4

- **Estado:** Aceptada
- **Fecha:** 2026-12-24
- **Decisiones:** D14, D15, D16 y D17; riesgo R8
- **Plan:** [PHASE4.md](../PHASE4.md) §9
- **Modifica:** [ADR 0006](0006-frecuencias-y-retencion.md) (historial de procesos y contenido del nivel crudo)

## Contexto

La Fase 4 guarda las métricas en SQLite. PHASE0 y el ADR 0006 dejaron un diseño provisional. Al preparar el plan, las mediciones previas ([DATABASE.md](../DATABASE.md)) y el código de las Fases 2 y 3 mostraron cuatro puntos que convenía decidir antes de crear el esquema, porque cambiarlos con datos ya guardados cuesta más.

## Decisión

| Tema | Decisión | Motivo |
| --- | --- | --- |
| **D14** Historial de procesos | **Fuera del MVP.** No se crea `process_samples` | Ninguna vista del MVP lo mostraría, sería la tabla con más filas y obligaría a recolectar procesos con la vista cerrada. El alcance del MVP (PHASE0 §11) solo incluye CPU, RAM, disco y red |
| **D15** Migraciones | **Migrador propio** sobre `user_version`, con una transacción por versión | `rusqlite_migration` 2.9.0 exige `rusqlite` 0.43 y no se puede combinar con la 0.44 (comprobado el 2026-12-24). La función necesaria es corta |
| **D16** Nivel crudo | **Media y máximo** de cada ventana de almacenamiento | Solo con la media, un pico de 1 s al 100 % aparece como un 20 % en una ventana de 5 s |
| **D17** Entrada del escritor | **Un hilo que lee el `broadcast`** del sampler y recupera del *ring buffer* si recibe `Lagged` | Un `mpsc` acotado necesitaría otro hilo que lo llenara. El cierre del `broadcast` ya sirve como señal para guardar el último lote |

Además, el esquema no incluye la tabla `settings` (los ajustes viven en `settings.json` desde la 3.12) ni `cpu_per_core` (ninguna vista del MVP lo muestra).

## Consecuencias

**Positivas**

- Los picos cortos se conservan en todos los niveles de resolución.
- Menos piezas: un hilo, ninguna cola nueva y una dependencia menos.
- `rusqlite` se puede actualizar sin esperar a otra librería.

**Negativas / costes**

- El historial del MVP no dirá qué programa causó un pico. Se podrá añadir después con una migración, pero no para fechas anteriores.
- Mantenemos y probamos nosotros el código de migraciones.
- Guardar también el máximo ocupa algo más de espacio.
- Un retraso del escritor mayor que el *ring buffer* (300 muestras, 5 min a 1 s) pierde datos. Se cuentan, se registran y se avisa.
