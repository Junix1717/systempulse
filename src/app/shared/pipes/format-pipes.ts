import { Pipe, PipeTransform } from '@angular/core';

import {
  ByteUnits,
  Metric,
  NO_DATA,
  formatBits,
  formatBytes,
  formatDuration,
  formatFrequency,
  formatPercent,
  formatRate,
} from './format';

// Pipes puros sobre `format.ts`. Sin dato muestran «—»; si hay un motivo que
// explicar, usar `<sp-unavailable>`.

@Pipe({ name: 'bytes' })
export class BytesPipe implements PipeTransform {
  transform(bytes: Metric, units?: ByteUnits): string {
    return formatBytes(bytes, units) ?? NO_DATA;
  }
}

@Pipe({ name: 'rate' })
export class RatePipe implements PipeTransform {
  transform(bytesPerSec: Metric, units?: ByteUnits): string {
    return formatRate(bytesPerSec, units) ?? NO_DATA;
  }
}

/** Recibe bytes/s, como los da el backend, y muestra bits/s. */
@Pipe({ name: 'bits' })
export class BitsPipe implements PipeTransform {
  transform(bytesPerSec: Metric): string {
    return formatBits(bytesPerSec) ?? NO_DATA;
  }
}

@Pipe({ name: 'percent' })
export class PercentPipe implements PipeTransform {
  transform(percent: Metric, digits?: number): string {
    return formatPercent(percent, digits) ?? NO_DATA;
  }
}

/** Recibe MHz y muestra GHz. */
@Pipe({ name: 'frequency' })
export class FrequencyPipe implements PipeTransform {
  transform(mhz: Metric): string {
    return formatFrequency(mhz) ?? NO_DATA;
  }
}

@Pipe({ name: 'duration' })
export class DurationPipe implements PipeTransform {
  transform(ms: Metric): string {
    return formatDuration(ms) ?? NO_DATA;
  }
}
