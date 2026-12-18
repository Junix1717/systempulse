import { Component, computed, inject, signal } from '@angular/core';

import type { MemoryMetrics } from '../../core/generated/MemoryMetrics';
import { SettingsStore } from '../../core/stores/settings.store';
import { TelemetryStore, seriesKey } from '../../core/stores/telemetry.store';
import { Chart, ChartSeries } from '../../shared/components/chart';
import { PERCENT_SCALE } from '../../shared/components/chart-scale';
import { Unavailable } from '../../shared/components/unavailable';
import { TIME_WINDOWS, WindowToggle } from '../../shared/components/window-toggle';
import { MetricFormat, formatPercent } from '../../shared/pipes/format';
import type { Fact } from '../cpu/cpu-page';

/** Archivo de paginación: usado de total, o por qué no hay dato. */
function pagefile(memory: MemoryMetrics, format: MetricFormat): Pick<Fact, 'value' | 'reason'> {
  const { pagefileUsedBytes: used, pagefileTotalBytes: total } = memory;
  if (used === null || total === null) {
    return { value: null, reason: 'Windows no dio el uso del archivo de paginación' };
  }
  if (total === 0) return { value: 'Sin archivo de paginación', reason: '' };
  return { value: `${format.bytes(used)} de ${format.bytes(total)}`, reason: '' };
}

/**
 * Vista Memoria (tarea 3.6): memoria física, comprometida y archivo de
 * paginación, con la historia del uso. Lee la suscripción del shell.
 */
@Component({
  selector: 'sp-memory-page',
  imports: [Chart, Unavailable, WindowToggle],
  styleUrl: './memory-page.scss',
  templateUrl: './memory-page.html',
})
export class MemoryPage {
  private readonly telemetry = inject(TelemetryStore);
  private readonly settings = inject(SettingsStore);

  protected readonly scale = PERCENT_SCALE;
  protected readonly windowMs = signal(TIME_WINDOWS[0].ms);
  protected readonly streamError = this.telemetry.error;

  protected readonly facts = computed<Fact[]>(() => {
    const memory = this.telemetry.latest()?.memory;
    const reason = 'Esperando la primera muestra';
    const format = this.settings.format();
    const bytes = (value: number | undefined) => format.bytes(value);
    const commitPct =
      memory && memory.commitLimitBytes > 0
        ? (memory.commitUsedBytes / memory.commitLimitBytes) * 100
        : null;
    return [
      {
        id: 'used',
        label: 'En uso',
        value: bytes(memory?.usedBytes),
        reason,
        note: memory && `${formatPercent(this.telemetry.memoryUsedPct())} del total`,
      },
      { id: 'available', label: 'Disponible', value: bytes(memory?.availableBytes), reason },
      { id: 'total', label: 'Total', value: bytes(memory?.totalBytes), reason },
      {
        id: 'commit',
        label: 'Comprometida',
        value: memory
          ? `${bytes(memory.commitUsedBytes)} de ${bytes(memory.commitLimitBytes)}`
          : null,
        reason,
        note:
          memory && `${formatPercent(commitPct) ?? '—'} del límite (RAM + archivo de paginación)`,
      },
      {
        id: 'pagefile',
        label: 'Archivo de paginación',
        ...(memory ? pagefile(memory, format) : { value: null, reason }),
      },
    ];
  });

  /** Historia del uso en %: hasta 5 min (lo que guarda el ring buffer). */
  protected readonly history = computed(() => {
    // Las series no son signals: `revision` avisa de que cambiaron.
    this.telemetry.revision();
    const { series } = this.telemetry;
    const usage = series.get(seriesKey.memoryUsedPct)?.toArray() ?? [];
    const chart: ChartSeries[] = [{ name: 'En uso', resource: 'memory', values: usage }];
    return { times: series.times.toArray(), series: chart };
  });
}
