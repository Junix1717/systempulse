import { Component, computed, inject, signal } from '@angular/core';

import { StaticInfoStore } from '../../core/stores/static-info.store';
import { TelemetryStore, seriesKey } from '../../core/stores/telemetry.store';
import { Chart, ChartSeries } from '../../shared/components/chart';
import { PERCENT_SCALE } from '../../shared/components/chart-scale';
import { CoreGrid } from '../../shared/components/core-grid';
import { Unavailable } from '../../shared/components/unavailable';
import { TIME_WINDOWS, WindowToggle } from '../../shared/components/window-toggle';
import { formatFrequency, formatPercent } from '../../shared/pipes/format';

export interface Fact {
  id: string;
  label: string;
  value: string | null;
  /** Por qué falta, si `value` es `null`. */
  reason: string;
  /** Aclaración que se ve siempre, debajo del valor. */
  note?: string;
}

/**
 * Frecuencia base por tipo de núcleo. En una CPU híbrida, la base mayor es la
 * de los núcleos de rendimiento (P) y el resto, de eficiencia (E).
 */
export function baseByKind(perCoreMhz: readonly number[], logicalCores: number): string | null {
  if (perCoreMhz.length !== logicalCores || logicalCores === 0) return null;
  const max = Math.max(...perCoreMhz);
  const others = [...new Set(perCoreMhz.filter((mhz) => mhz < max))].sort((a, b) => b - a);
  if (!others.length) return formatFrequency(max);
  return [`P: ${formatFrequency(max)}`, ...others.map((mhz) => `E: ${formatFrequency(mhz)}`)].join(
    ' · ',
  );
}

/**
 * Vista CPU (tarea 3.6): uso total con su historia, uso por procesador lógico,
 * frecuencias y datos del procesador. Lee la suscripción del shell.
 */
@Component({
  selector: 'sp-cpu-page',
  imports: [Chart, CoreGrid, Unavailable, WindowToggle],
  styleUrl: './cpu-page.scss',
  templateUrl: './cpu-page.html',
})
export class CpuPage {
  private readonly staticInfo = inject(StaticInfoStore);
  private readonly telemetry = inject(TelemetryStore);

  protected readonly scale = PERCENT_SCALE;
  protected readonly windowMs = signal(TIME_WINDOWS[0].ms);
  protected readonly info = this.staticInfo.info;
  protected readonly streamError = this.telemetry.error;
  protected readonly latest = this.telemetry.latest;

  protected readonly facts = computed<Fact[]>(() => {
    const cpu = this.latest()?.cpu;
    const info = this.info();
    const waiting = cpu ? 'Windows no dio un valor válido' : 'Esperando la primera muestra';
    const noInfo = info ? 'Windows no dio este dato' : 'Esperando al backend';
    const cores = info && [
      ...(info.physicalCores === null ? [] : [`${info.physicalCores} físicos`]),
      `${info.logicalCores} lógicos`,
    ];
    const base =
      info &&
      (baseByKind(info.perCoreBaseMhz, info.logicalCores) ?? formatFrequency(info.baseFreqMhz));
    return [
      { id: 'usage', label: 'Uso', value: formatPercent(cpu?.totalPct), reason: waiting },
      {
        id: 'speed',
        label: 'Velocidad',
        value: formatFrequency(cpu?.nominalFreqMhz),
        reason: waiting,
        note: 'Como en el Administrador de tareas',
      },
      {
        id: 'effective',
        label: 'Velocidad efectiva',
        value: formatFrequency(cpu?.effectiveFreqMhz),
        reason: waiting,
        note: 'Estimación: indicio de turbo o throttling, no una medida',
      },
      { id: 'cores', label: 'Núcleos', value: cores?.join(' · ') ?? null, reason: noInfo },
      { id: 'base', label: 'Velocidad base', value: base ?? null, reason: noInfo },
      {
        id: 'temperature',
        label: 'Temperatura',
        value: null,
        reason: 'No disponible sin driver',
        note: 'No disponible sin driver',
      },
    ];
  });

  /** Historia del uso total: hasta 5 min (lo que guarda el ring buffer). */
  protected readonly history = computed(() => {
    // Las series no son signals: `revision` avisa de que cambiaron.
    this.telemetry.revision();
    const { series } = this.telemetry;
    const usage = series.get(seriesKey.cpuTotal)?.toArray() ?? [];
    const fallback = series.get(seriesKey.cpuFallback)?.toArray();
    const marked = fallback?.map((value) => value !== null);
    const chart: ChartSeries[] = [{ name: 'Uso', resource: 'cpu', values: usage, marked }];
    return { times: series.times.toArray(), series: chart };
  });

  /** Muestras de la ventana visible cuyo uso salió de la fuente de respaldo. */
  protected readonly fallbackCount = computed(() => {
    const { times, series } = this.history();
    const end = times.at(-1) ?? 0;
    const marked = series[0].marked ?? [];
    return marked.filter((flag, i) => flag && (times[i] ?? 0) >= end - this.windowMs()).length;
  });

  protected readonly coreCount = computed(
    () => this.info()?.logicalCores ?? this.latest()?.cpu.perCorePct.length ?? 0,
  );
}
