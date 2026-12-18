/**
 * Formato de las métricas para la interfaz (D13: unidades por defecto como el
 * Administrador de tareas).
 *
 * Son funciones puras. Devuelven `null` cuando no hay dato, para que quien
 * pinta decida cómo explicarlo (`<sp-unavailable>`): «sin dato» nunca es 0.
 */

/** Binarias (1 GB = 1024³ B, rotuladas «GB» como hace Windows) o decimales. */
export type ByteUnits = 'binary' | 'decimal';
/** La red en bits/s (como el Administrador de tareas) o en bytes/s. */
export type NetworkUnits = 'bits' | 'bytes';

/** Las unidades que elige el usuario en Configuración (tarea 3.9). */
export interface Units {
  bytes: ByteUnits;
  network: NetworkUnits;
}

/** Por defecto, como el Administrador de tareas (D13). */
export const DEFAULT_UNITS: Units = { bytes: 'binary', network: 'bits' };

export type Metric = number | null | undefined;

/** Lo que se muestra cuando no hay dato. */
export const NO_DATA = '—';

const LOCALE = 'es';
/** Espacio que no se parte: el número y su unidad van siempre en la misma línea. */
const NBSP = ' ';
const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
/** Empieza en Kbps, como el Administrador de tareas. */
const BIT_UNITS = ['Kbps', 'Mbps', 'Gbps', 'Tbps'];

/** Crear un `Intl.NumberFormat` es caro para hacerlo en cada celda: se reutilizan. */
const formatters = new Map<number, Intl.NumberFormat>();

function decimal(value: number, digits: number): string {
  let formatter = formatters.get(digits);
  if (!formatter) {
    formatter = new Intl.NumberFormat(LOCALE, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
    formatters.set(digits, formatter);
  }
  return formatter.format(value);
}

function isMissing(value: Metric): value is null | undefined {
  return value == null || !Number.isFinite(value);
}

/** Elige la unidad después de redondear: 1023,96 MB es «1,0 GB», no «1024,0 MB». */
function scaled(value: number, base: number, units: readonly string[]): string {
  const digits = (unit: number) => (units[unit] === 'B' ? 0 : 1);
  let unit = 0;
  while (unit < units.length - 1 && Number(value.toFixed(digits(unit))) >= base) {
    value /= base;
    unit++;
  }
  return `${decimal(value, digits(unit))}${NBSP}${units[unit]}`;
}

/** Tamaño: `16,0 GB`. */
export function formatBytes(bytes: Metric, units: ByteUnits = 'binary'): string | null {
  if (isMissing(bytes)) return null;
  return scaled(bytes, units === 'binary' ? 1024 : 1000, BYTE_UNITS);
}

/** Velocidad en bytes por segundo: `12,4 MB/s`. */
export function formatRate(bytesPerSec: Metric, units: ByteUnits = 'binary'): string | null {
  const text = formatBytes(bytesPerSec, units);
  return text && `${text}/s`;
}

/** Velocidad de red en bits por segundo, **a partir de bytes/s**: `8,0 Mbps`. */
export function formatBits(bytesPerSec: Metric): string | null {
  return isMissing(bytesPerSec) ? null : scaled((bytesPerSec * 8) / 1000, 1000, BIT_UNITS);
}

/** Velocidad de red, recibida en bytes/s, en la unidad elegida. */
export function formatNetwork(bytesPerSec: Metric, units: Units = DEFAULT_UNITS): string | null {
  return units.network === 'bits' ? formatBits(bytesPerSec) : formatRate(bytesPerSec, units.bytes);
}

/** Formatos que dependen de las unidades elegidas, ya aplicadas. */
export interface MetricFormat {
  readonly units: Units;
  bytes(bytes: Metric): string | null;
  rate(bytesPerSec: Metric): string | null;
  network(bytesPerSec: Metric): string | null;
}

export function metricFormat(units: Units = DEFAULT_UNITS): MetricFormat {
  return {
    units,
    bytes: (bytes) => formatBytes(bytes, units.bytes),
    rate: (bytesPerSec) => formatRate(bytesPerSec, units.bytes),
    network: (bytesPerSec) => formatNetwork(bytesPerSec, units),
  };
}

/** Porcentaje de 0 a 100: `23,4 %`. */
export function formatPercent(percent: Metric, digits = 1): string | null {
  return isMissing(percent) ? null : `${decimal(percent, digits)}${NBSP}%`;
}

/** Frecuencia a partir de MHz: `2,61 GHz`. */
export function formatFrequency(mhz: Metric): string | null {
  return isMissing(mhz) ? null : `${decimal(mhz / 1000, 2)}${NBSP}GHz`;
}

/**
 * Duración como el «Tiempo de actividad» del Administrador de tareas,
 * `días:hh:mm:ss`. Una negativa (el reloj retrocedió) no es un dato válido.
 */
export function formatDuration(ms: Metric): string | null {
  if (isMissing(ms) || ms < 0) return null;
  const seconds = Math.floor(ms / 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor(seconds / 3600) % 24;
  const minutes = Math.floor(seconds / 60) % 60;
  return `${days}:${two(hours)}:${two(minutes)}:${two(seconds % 60)}`;
}
