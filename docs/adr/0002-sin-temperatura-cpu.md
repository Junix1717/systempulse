# ADR 0002 — Temperatura de CPU fuera de alcance (sin drivers de kernel)

- **Estado:** Aceptada
- **Fecha:** 2026-12-12
- **Decisión de Fase 0:** D2 ([PHASE0.md §13](../PHASE0.md)); riesgo R2

## Contexto

En Windows no hay ninguna API oficial en modo usuario que dé la temperatura real de la CPU. El dato está en registros internos del procesador (MSR) o en el controlador de la placa base, y para leerlo hace falta código en modo kernel.

El brief exige funcionamiento local, mínimo privilegio y no ocultar limitaciones técnicas (regla 8).

## Opciones consideradas

1. **No mostrar la temperatura de CPU y avisar de forma visible en la UI.**
2. **WMI `MSAcpi_ThermalZoneTemperature`.** Requiere admin y devuelve la zona térmica ACPI, no la CPU: en muchos equipos el valor es fijo, falso o no existe. Presentarlo como temperatura de CPU sería engañoso.
3. **WinRing0.** Defender lo marca como driver vulnerable (CVE-2020-14979) desde marzo de 2025. Distribuirlo metería una vulnerabilidad conocida en el equipo del usuario.
4. **PawnIO.** Es un driver firmado y moderno, pero sigue siendo de kernel, necesita admin para instalarse y es una dependencia externa. Rompe el mínimo privilegio.
5. **Leer los valores de LibreHardwareMonitor o HWiNFO si ya están instalados.** SystemPulse no instalaría nada, pero dependería de que otra app esté en ejecución.

## Decisión

Opción 1. La vista CPU muestra «No disponible sin driver» junto a una explicación breve. La limitación se documenta en el README.

La opción 5 queda anotada como posible integración opcional **después de la v1**. Se implementaría como otro `Collector` sin tocar la arquitectura (ADR 0001).

## Consecuencias

**Positivas**

- SystemPulse funciona como usuario estándar, sin instalar drivers ni pedir elevación.
- No se introduce superficie de ataque en modo kernel.
- Nunca se muestra un dato térmico falso o engañoso.

**Negativas / costes**

- Falta un dato que muchos usuarios esperan de un monitor de hardware.
- La frecuencia efectiva (PDH) y el uso por núcleo pueden sugerir *throttling* térmico, pero solo se presentan como indicio, no como medida.

## Alcance

Esta decisión afecta solo a la temperatura de CPU y de placa base. La temperatura de GPU sigue en el plan para la v0.3 (NVML en NVIDIA; en AMD e Intel según el fabricante, con degradación explícita).
