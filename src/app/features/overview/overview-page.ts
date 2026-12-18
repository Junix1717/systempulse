import { Component, computed, inject } from '@angular/core';

import { SettingsStore } from '../../core/stores/settings.store';
import { StaticInfoStore } from '../../core/stores/static-info.store';
import {
  TelemetryStore,
  diskTotals,
  networkTotals,
  seriesKey,
} from '../../core/stores/telemetry.store';
import {
  ChartScale,
  PERCENT_SCALE,
  networkScale,
  rateScale,
} from '../../shared/components/chart-scale';
import { Resource } from '../../shared/components/line-segments';
import { MetricCard } from '../../shared/components/metric-card';
import { Unavailable } from '../../shared/components/unavailable';
import { NO_DATA, formatDuration, formatFrequency, formatPercent } from '../../shared/pipes/format';

/** Tiempo que cubren los minigráficos. */
const SPARKLINE_MS = 60_000;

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
  private readonly settings = inject(SettingsStore);

  /** Muestras que caben en 60 s con el intervalo elegido (60 a 1 s, 12 a 5 s). */
  protected readonly points = computed(() =>
    Math.max(2, Math.round(SPARKLINE_MS / this.settings.intervalMs())),
  );
  protected readonly streamError = this.telemetry.error;
  protected readonly infoError = this.staticInfo.error;

  protected readonly cards = computed<Card[]>(() => {
    const snapshot = this.telemetry.latest();
    const waiting = 'Esperando la primera muestra';
    const noRate = 'Aún no hay dos lecturas para calcular la velocidad';
    const disk = snapshot && diskTotals(snapshot);
    const network = snapshot && networkTotals(snapshot);
    const format = this.settings.format();
    const rate = (bytes: number | null | undefined) => format.rate(bytes) ?? NO_DATA;
    const speed = (bytes: number | null | undefined) => format.network(bytes) ?? NO_DATA;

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
          ? `${format.bytes(snapshot.memory.usedBytes)} de ${format.bytes(snapshot.memory.totalBytes)}`
          : '',
        ...this.history(seriesKey.memoryUsedPct, PERCENT_SCALE),
      },
      {
        resource: 'disk',
        title: 'Disco',
        value: format.rate(disk?.total),
        reason: snapshot ? noRate : waiting,
        secondary: `Lectura: ${rate(disk?.read)} · Escritura: ${rate(disk?.write)}`,
        ...this.history(seriesKey.diskTotal, rateScale(format.units.bytes)),
      },
      {
        resource: 'network',
        title: 'Red',
        value: format.network(network?.total),
        reason: !snapshot ? waiting : snapshot.networks.length ? noRate : 'Sin red activa',
        secondary: `Bajada: ${speed(network?.rx)} · Subida: ${speed(network?.tx)}`,
        ...this.history(seriesKey.networkTotal, networkScale(format.units)),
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
      { label: 'Memoria', value: this.settings.format().bytes(info?.totalMemoryBytes), reason },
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
    const series = this.telemetry.series.get(key)?.tail(this.points()) ?? [];
    return { series, max: scale.ceiling(Math.max(0, ...series.map((value) => value ?? 0))) };
  }
}
