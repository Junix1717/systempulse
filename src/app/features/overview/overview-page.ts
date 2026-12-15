import { Component, computed, inject } from '@angular/core';

import { StaticInfoStore } from '../../core/stores/static-info.store';
import {
  TelemetryStore,
  diskTotals,
  networkTotals,
  seriesKey,
} from '../../core/stores/telemetry.store';
import {
  BITS_SCALE,
  ChartScale,
  PERCENT_SCALE,
  rateScale,
} from '../../shared/components/chart-scale';
import { Resource } from '../../shared/components/line-segments';
import { MetricCard } from '../../shared/components/metric-card';
import { Unavailable } from '../../shared/components/unavailable';
import {
  NO_DATA,
  formatBits,
  formatBytes,
  formatDuration,
  formatFrequency,
  formatPercent,
  formatRate,
} from '../../shared/pipes/format';

/** Muestras de los minigráficos: 60 s al intervalo por defecto (1 s). */
const SPARKLINE_POINTS = 60;

interface Card {
  resource: Resource;
  title: string;
  value: string | null;
  reason: string;
  secondary: string;
  series: (number | null)[];
  max: number;
}

interface Fact {
  label: string;
  value: string | null;
  /** Por qué falta, si `value` es `null`. */
  reason: string;
}

/**
 * Vista general (tarea 3.5): CPU, memoria, disco y red con su último minuto, y
 * los datos del equipo. No abre ninguna suscripción: lee la del shell.
 */
@Component({
  selector: 'sp-overview-page',
  imports: [MetricCard, Unavailable],
  styleUrl: './overview-page.scss',
  templateUrl: './overview-page.html',
})
export class OverviewPage {
  private readonly staticInfo = inject(StaticInfoStore);
  private readonly telemetry = inject(TelemetryStore);

  protected readonly points = SPARKLINE_POINTS;
  protected readonly streamError = this.telemetry.error;
  protected readonly infoError = this.staticInfo.error;

  protected readonly cards = computed<Card[]>(() => {
    const snapshot = this.telemetry.latest();
    const waiting = 'Esperando la primera muestra';
    const noRate = 'Aún no hay dos lecturas para calcular la velocidad';
    const disk = snapshot && diskTotals(snapshot);
    const network = snapshot && networkTotals(snapshot);
    const rate = (bytes: number | null | undefined) => formatRate(bytes) ?? NO_DATA;
    const bits = (bytes: number | null | undefined) => formatBits(bytes) ?? NO_DATA;

    return [
      {
        resource: 'cpu',
        title: 'CPU',
        value: formatPercent(snapshot?.cpu.totalPct),
        reason: snapshot ? 'Windows no dio un valor válido' : waiting,
        secondary: `Velocidad: ${formatFrequency(snapshot?.cpu.nominalFreqMhz) ?? NO_DATA}`,
        ...this.history(seriesKey.cpuTotal, PERCENT_SCALE),
      },
      {
        resource: 'memory',
        title: 'Memoria',
        value: formatPercent(this.telemetry.memoryUsedPct()),
        reason: snapshot ? 'Windows no dio un valor válido' : waiting,
        secondary: snapshot
          ? `${formatBytes(snapshot.memory.usedBytes)} de ${formatBytes(snapshot.memory.totalBytes)}`
          : '',
        ...this.history(seriesKey.memoryUsedPct, PERCENT_SCALE),
      },
      {
        resource: 'disk',
        title: 'Disco',
        value: formatRate(disk?.total),
        reason: snapshot ? noRate : waiting,
        secondary: `Lectura: ${rate(disk?.read)} · Escritura: ${rate(disk?.write)}`,
        ...this.history(seriesKey.diskTotal, rateScale()),
      },
      {
        resource: 'network',
        title: 'Red',
        value: formatBits(network?.total),
        reason: !snapshot ? waiting : snapshot.networks.length ? noRate : 'Sin red activa',
        secondary: `Bajada: ${bits(network?.rx)} · Subida: ${bits(network?.tx)}`,
        ...this.history(seriesKey.networkTotal, BITS_SCALE),
      },
    ];
  });

  protected readonly facts = computed<Fact[]>(() => {
    const info = this.staticInfo.info();
    const reason = info ? 'Windows no dio este dato' : 'Esperando al backend';
    const cores = info && [
      ...(info.physicalCores === null ? [] : [`${info.physicalCores} físicos`]),
      `${info.logicalCores} lógicos`,
    ];
    return [
      { label: 'Procesador', value: info?.cpuModel ?? null, reason },
      { label: 'Núcleos', value: cores?.join(' · ') ?? null, reason },
      { label: 'Velocidad base', value: formatFrequency(info?.baseFreqMhz), reason },
      { label: 'Temperatura de CPU', value: null, reason: 'No disponible sin driver' },
      { label: 'Memoria', value: formatBytes(info?.totalMemoryBytes), reason },
      { label: 'Windows', value: info?.osVersion ?? null, reason },
      { label: 'Equipo', value: info?.hostname ?? null, reason },
      { label: 'Tiempo encendido', value: this.uptime(), reason },
    ];
  });

  /** Se calcula con la hora de la última muestra: no hace falta un temporizador. */
  private readonly uptime = computed(() => {
    const bootTimeMs = this.staticInfo.info()?.bootTimeMs ?? null;
    const snapshot = this.telemetry.latest();
    return snapshot && bootTimeMs !== null ? formatDuration(snapshot.tsMs - bootTimeMs) : null;
  });

  /** Último minuto de una serie y el máximo de su eje. */
  private history(key: string, scale: ChartScale): Pick<Card, 'series' | 'max'> {
    // El buffer no es un signal: `revision` avisa de que cambió.
    this.telemetry.revision();
    const series = this.telemetry.series.get(key)?.tail(SPARKLINE_POINTS) ?? [];
    return { series, max: scale.ceiling(Math.max(0, ...series.map((value) => value ?? 0))) };
  }
}
