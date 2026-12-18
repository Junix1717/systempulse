import { Component, computed, inject, linkedSignal, signal } from '@angular/core';

import type { NetworkMetrics } from '../../core/generated/NetworkMetrics';
import { SettingsStore } from '../../core/stores/settings.store';
import { TelemetryStore, networkTotals, seriesKey } from '../../core/stores/telemetry.store';
import { Chart, ChartSeries } from '../../shared/components/chart';
import { networkScale } from '../../shared/components/chart-scale';
import { TIME_WINDOWS, WindowToggle } from '../../shared/components/window-toggle';
import { MetricFormat, NO_DATA, metricFormat } from '../../shared/pipes/format';

export interface Interface {
  id: string;
  name: string;
  adapter: string;
  rx: string;
  tx: string;
  received: string;
  sent: string;
}

/**
 * Datos de una interfaz tal como se muestran: velocidades en bits/s por
 * defecto (D13) o en la unidad elegida en Configuración.
 */
export function describeInterface(
  network: NetworkMetrics,
  format: MetricFormat = metricFormat(),
): Interface {
  return {
    id: network.id,
    name: network.name,
    adapter: network.adapter,
    rx: format.network(network.rxBps) ?? NO_DATA,
    tx: format.network(network.txBps) ?? NO_DATA,
    received: format.bytes(network.rxTotalBytes) ?? NO_DATA,
    sent: format.bytes(network.txTotalBytes) ?? NO_DATA,
  };
}

/**
 * Vista Red (tarea 3.6): interfaces físicas activas con su tráfico y el gráfico
 * de la seleccionada. Lee la suscripción del shell.
 */
@Component({
  selector: 'sp-network-page',
  imports: [Chart, WindowToggle],
  styleUrl: './network-page.scss',
  templateUrl: './network-page.html',
})
export class NetworkPage {
  private readonly telemetry = inject(TelemetryStore);
  private readonly settings = inject(SettingsStore);

  protected readonly scale = computed(() => networkScale(this.settings.units()));
  protected readonly windowMs = signal(TIME_WINDOWS[0].ms);
  protected readonly streamError = this.telemetry.error;
  protected readonly waiting = computed(() => this.telemetry.latest() === null);

  protected readonly interfaces = computed(() => {
    const format = this.settings.format();
    return (this.telemetry.latest()?.networks ?? []).map((n) => describeInterface(n, format));
  });

  /** Tráfico de todas las interfaces, si hay más de una. */
  protected readonly totals = computed(() => {
    const snapshot = this.telemetry.latest();
    if (!snapshot || snapshot.networks.length < 2) return null;
    const { rx, tx } = networkTotals(snapshot);
    const format = this.settings.format();
    return { rx: format.network(rx) ?? NO_DATA, tx: format.network(tx) ?? NO_DATA };
  });

  /** La elegida; si desaparece (se desconecta), la primera de la lista. */
  protected readonly selected = linkedSignal<Interface[], string | null>({
    source: this.interfaces,
    computation: (interfaces, previous) => {
      const kept = previous && interfaces.find((item) => item.id === previous.value);
      return kept?.id ?? interfaces[0]?.id ?? null;
    },
  });

  protected readonly selectedName = computed(
    () => this.interfaces().find((item) => item.id === this.selected())?.name ?? '',
  );

  protected readonly history = computed(() => {
    // Las series no son signals: `revision` avisa de que cambiaron.
    this.telemetry.revision();
    const id = this.selected();
    const { series } = this.telemetry;
    const values = (key: string) => series.get(key)?.toArray() ?? [];
    const chart: ChartSeries[] = id
      ? [
          { name: 'Bajada', resource: 'network', values: values(seriesKey.networkRx(id)) },
          {
            name: 'Subida',
            resource: 'network',
            values: values(seriesKey.networkTx(id)),
            dashed: true,
          },
        ]
      : [];
    return { times: series.times.toArray(), series: chart };
  });
}
