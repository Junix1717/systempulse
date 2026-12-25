import {
  ByteUnits,
  DEFAULT_UNITS,
  Metric,
  Units,
  formatBits,
  formatBytes,
  formatPercent,
  formatRate,
} from '../pipes/format';

/** Eje Y de un gráfico: cómo se rotula y hasta dónde llega. */
export interface ChartScale {
  format(value: Metric): string | null;
  /** Máximo del eje para unos datos que llegan hasta `max`. */
  ceiling(max: number): number;
}

/** Con `base` 1000: sus cuartos son cifras redondas (0,5; 1; 2; 5; 10…). */
const DECIMAL_STEPS = [1, 2, 4, 8, 20, 40, 80, 200, 400, 800];
/** Con `base` 1024: potencias de 2. */
const BINARY_STEPS = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];

/**
 * Primer máximo «redondo» en la unidad mostrada que no queda por debajo de
 * `value`. ECharts redondea en base 10 y rotularía «1,9 MB/s» en vez de «2,0».
 */
function niceCeiling(value: number, base: 1000 | 1024): number {
  const steps = base === 1024 ? BINARY_STEPS : DECIMAL_STEPS;
  let unit = 1;
  while (value > unit * base) unit *= base;
  const step = steps.find((candidate) => candidate * unit >= value) ?? base;
  return step * unit;
}

/** Datos en bytes. Con `total`, el eje llega justo hasta él (la memoria instalada). */
export function bytesScale(units: ByteUnits = 'binary', total: number | null = null): ChartScale {
  return {
    format: (value) => formatBytes(value, units),
    ceiling: (max) => Math.max(total ?? niceCeiling(max, units === 'binary' ? 1024 : 1000), max),
  };
}

/** Siempre de 0 a 100: con un eje ajustado, un 3 % parecería un pico. */
export const PERCENT_SCALE: ChartScale = {
  format: (value) => formatPercent(value, 0),
  ceiling: () => 100,
};

/** Datos en bytes/s. El mínimo evita que unos pocos KB/s parezcan un pico. */
export function rateScale(units: ByteUnits = 'binary'): ChartScale {
  const base = units === 'binary' ? 1024 : 1000;
  const floor = units === 'binary' ? 128 * 1024 : 200 * 1000;
  return {
    format: (value) => formatRate(value, units),
    ceiling: (max) => niceCeiling(Math.max(max, floor), base),
  };
}

/** Datos en **bytes/s**, rotulados en bits/s. */
export const BITS_SCALE: ChartScale = {
  format: formatBits,
  ceiling: (max) => niceCeiling(Math.max(max * 8, 80_000), 1000) / 8,
};

/** Datos de red en **bytes/s**, rotulados en la unidad elegida. */
export function networkScale(units: Units = DEFAULT_UNITS): ChartScale {
  return units.network === 'bits' ? BITS_SCALE : rateScale(units.bytes);
}
