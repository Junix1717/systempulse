import { Component, computed, inject, linkedSignal, signal } from '@angular/core';

import type { DiskKind } from '../../core/generated/DiskKind';
import type { DiskMetrics } from '../../core/generated/DiskMetrics';
import { SettingsStore } from '../../core/stores/settings.store';
import { TelemetryStore, seriesKey } from '../../core/stores/telemetry.store';
import { Chart, ChartSeries } from '../../shared/components/chart';
import { rateScale } from '../../shared/components/chart-scale';
import { Unavailable } from '../../shared/components/unavailable';
import { TIME_WINDOWS, WindowToggle } from '../../shared/components/window-toggle';
import { MetricFormat, NO_DATA, formatPercent, metricFormat } from '../../shared/pipes/format';

/** Por encima de este uso, la barra de capacidad avisa (como el Explorador de archivos). */
export const FULL_PCT = 90;

const KIND_LABEL: Record<DiskKind, string> = {
  ssd: 'SSD',
  hdd: 'HDD',
  removable: 'Extraíble',
  unknown: 'Tipo desconocido',
};

export interface Volume {
  id: string;
  name: string;
  details: string;
  /** Porcentaje ocupado, o `null` si no se conoce la capacidad. */
  usedPct: number | null;
  capacity: string | null;
  read: string;
  write: string;
}

/** Datos de un volumen tal como se muestran, en las unidades elegidas. */
export function describeVolume(disk: DiskMetrics, format: MetricFormat = metricFormat()): Volume {
  const { totalBytes: total, availableBytes: free } = disk;
  const known = total !== null && free !== null && total > 0;
  const usedPct = known ? ((total - free) / total) * 100 : null;
  return {
    id: disk.id,
    name: disk.label ? `${disk.id} ${disk.label}` : disk.id,
    details: [KIND_LABEL[disk.kind], disk.fileSystem].filter(Boolean).join(' · '),
    usedPct,
    capacity: known
      ? `${format.bytes(free)} libres de ${format.bytes(total)} (${formatPercent(usedPct, 0)} ocupado)`
      : null,
    read: format.rate(disk.readBps) ?? NO_DATA,
    write: format.rate(disk.writeBps) ?? NO_DATA,
  };
}

/**
 * Vista Almacenamiento (tarea 3.6): volúmenes con su capacidad y actividad, y
 * el gráfico del seleccionado. Los extraíbles aparecen y desaparecen solos,
 * porque la lista sale de cada snapshot. Lee la suscripción del shell.
 */
@Component({
  selector: 'sp-storage-page',
  imports: [Chart, Unavailable, WindowToggle],
  styleUrl: './storage-page.scss',
  templateUrl: './storage-page.html',
})
export class StoragePage {
  private readonly telemetry = inject(TelemetryStore);
  private readonly settings = inject(SettingsStore);

  protected readonly full = FULL_PCT;
  protected readonly windowMs = signal(TIME_WINDOWS[0].ms);
  protected readonly streamError = this.telemetry.error;
  protected readonly waiting = computed(() => this.telemetry.latest() === null);

  protected readonly volumes = computed(() => {
    const format = this.settings.format();
    return (this.telemetry.latest()?.disks ?? []).map((disk) => describeVolume(disk, format));
  });

  /** El elegido; si desaparece (un pendrive retirado), el primero de la lista. */
  protected readonly selected = linkedSignal<Volume[], string | null>({
    source: this.volumes,
    computation: (volumes, previous) => {
      const kept = previous && volumes.find((volume) => volume.id === previous.value);
      return kept?.id ?? volumes[0]?.id ?? null;
    },
  });

  protected readonly history = computed(() => {
    // Las series no son signals: `revision` avisa de que cambiaron.
    this.telemetry.revision();
    const id = this.selected();
    const { series } = this.telemetry;
    const values = (key: string) => series.get(key)?.toArray() ?? [];
    const chart: ChartSeries[] = id
      ? [
          { name: 'Lectura', resource: 'disk', values: values(seriesKey.diskRead(id)) },
          {
            name: 'Escritura',
            resource: 'disk',
            values: values(seriesKey.diskWrite(id)),
            dashed: true,
          },
        ]
      : [];
    const scale = rateScale(this.settings.units().bytes);
    return { times: series.times.toArray(), series: chart, scale };
  });
}
