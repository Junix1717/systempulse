import {
  Component,
  computed,
  effect,
  inject,
  linkedSignal,
  signal,
  untracked,
} from '@angular/core';

import type { History } from '../../core/generated/History';
import type { HistoryLevel } from '../../core/generated/HistoryLevel';
import type { HistoryRange } from '../../core/generated/HistoryRange';
import type { HistorySeries } from '../../core/generated/HistorySeries';
import type { StoreStatus } from '../../core/generated/StoreStatus';
import { SettingsStore } from '../../core/stores/settings.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { TelemetryService, errorText } from '../../core/tauri/telemetry.service';
import {
  Chart,
  ChartSeries,
  FULL_ZOOM,
  MIN_ZOOM_SPAN,
  ZoomRange,
} from '../../shared/components/chart';
import {
  ChartScale,
  PERCENT_SCALE,
  bytesScale,
  networkScale,
  rateScale,
} from '../../shared/components/chart-scale';
import { Resource } from '../../shared/components/line-segments';
import { Unavailable } from '../../shared/components/unavailable';
import { TimeWindow, WindowToggle } from '../../shared/components/window-toggle';
import { Metric, formatPercent } from '../../shared/pipes/format';

const HOUR_MS = 3_600_000;

const RANGES: readonly (TimeWindow & { range: HistoryRange; empty: string })[] = [
  {
    range: 'hour',
    label: '1 h',
    ms: HOUR_MS,
    empty: 'Los primeros datos aparecen alrededor de un minuto después de abrir la app.',
  },
  {
    range: 'day',
    label: '24 h',
    ms: 24 * HOUR_MS,
    empty: 'Los primeros datos aparecen a los pocos minutos de abrir la app.',
  },
  {
    range: 'week',
    label: '7 días',
    ms: 7 * 24 * HOUR_MS,
    empty: 'Cada punto resume 10 minutos y aparece cuando terminan.',
  },
  {
    range: 'month',
    label: '30 días',
    ms: 30 * 24 * HOUR_MS,
    empty: 'Cada punto resume una hora y aparece cuando termina. Prueba con 1 h o 24 h.',
  },
];

/** De qué medias es el percentil 95. */
const P95_NOTE: Record<HistoryLevel, string> = {
  raw: 'El percentil 95 es el de las medias de cada 5 segundos.',
  minute: 'El percentil 95 es el de las medias por minuto.',
  hour: 'El percentil 95 es el de las medias por hora: no hay datos por minuto de todo el tramo.',
};

interface StatRow {
  id: string;
  label: string;
  avg: string | null;
  max: string | null;
  p95: string | null;
}

interface Panel {
  id: 'cpu' | 'memory' | 'disk' | 'network';
  title: string;
  scale: ChartScale;
  series: ChartSeries[];
  stats: StatRow[];
}

/** Un aviso sobre el guardado, o `null` si todo va bien. */
export function describeStatus(status: StoreStatus | null): string | null {
  if (!status) return null;
  const { state } = status;
  switch (state.kind) {
    case 'disabled':
      return `El historial no se está guardando: ${state.reason}`;
    case 'failing':
      return `El último guardado falló y se reintenta solo: ${state.reason}`;
    case 'otherInstance':
      return 'Otra ventana de SystemPulse está guardando el historial.';
  }
  if (status.corruptCopy) {
    return `La base del historial estaba dañada y se empezó otra. La anterior se conserva en ${status.corruptCopy}`;
  }
  if (status.lostWindows || status.lostSamples) {
    return 'Una parte del historial de esta sesión no se pudo guardar.';
  }
  return null;
}

/** Media como línea y máximo como trazo tenue. */
function lines(
  name: string,
  resource: Resource,
  { avg, max }: HistorySeries,
  dashed = false,
): ChartSeries[] {
  return [
    { name, resource, values: avg, dashed },
    { name: `${name} (máx.)`, resource, values: max, dashed, faint: true },
  ];
}

/**
 * Vista Historial (tarea 4.6): CPU, memoria, disco y red guardados en los
 * últimos 60 minutos, 24 horas, 7 días o 30 días.
 *
 * Se recarga al cambiar de rango o de dispositivo y cada minuto. El aviso del
 * minuto sale de los snapshots, así que con la ventana minimizada (3.8) no se
 * consulta nada.
 */
@Component({
  selector: 'sp-history-page',
  imports: [Chart, Unavailable, WindowToggle],
  styleUrl: './history-page.scss',
  templateUrl: './history-page.html',
  host: {
    '[attr.data-range]': 'history()?.range',
    '[attr.data-start-ms]': 'history()?.startMs',
  },
})
export class HistoryPage {
  private readonly service = inject(TelemetryService);
  private readonly telemetry = inject(TelemetryStore);
  private readonly settings = inject(SettingsStore);

  protected readonly ranges = RANGES;
  /** Rango elegido, por su duración (es lo que maneja `sp-window-toggle`). */
  protected readonly rangeMs = signal(HOUR_MS);
  private readonly range = computed(() => RANGES.find((r) => r.ms === this.rangeMs()) ?? RANGES[0]);
  /** Unidad e interfaz elegidas; `null` es el total. */
  protected readonly disk = signal<number | null>(null);
  protected readonly network = signal<number | null>(null);

  protected readonly history = signal<History | null>(null);
  protected readonly error = signal<string | null>(null);
  private readonly status = signal<StoreStatus | null>(null);
  protected readonly notice = computed(() => describeStatus(this.status()));

  /** Compartido por los cuatro gráficos; vuelve al tramo completo con cada rango. */
  protected readonly zoom = linkedSignal<number, ZoomRange>({
    source: this.rangeMs,
    computation: () => FULL_ZOOM,
  });
  protected readonly zoomed = computed(() => this.zoom().end - this.zoom().start < 100);

  private readonly minute = computed(() => {
    const latest = this.telemetry.latest();
    return latest && Math.floor(latest.tsMs / 60_000);
  });
  /** Consulta en curso: la respuesta de una anterior se descarta. */
  private request = 0;

  protected readonly times = computed(() => {
    const history = this.history();
    return history ? history.cpu.avg.map((_, i) => history.startMs + i * history.stepMs) : [];
  });
  /** Entre el primer punto y el último. */
  protected readonly windowMs = computed(() => {
    const times = this.times();
    return times.length ? times[times.length - 1] - times[0] : 0;
  });

  /** Por qué no hay nada que dibujar, o `null` si hay algún dato. */
  protected readonly empty = computed(() => {
    const history = this.history();
    if (!history) return null;
    const all = [
      history.cpu,
      history.memory,
      history.diskRead,
      history.diskWrite,
      history.networkRx,
      history.networkTx,
    ];
    if (all.some(({ stats, avg }) => stats.avg !== null && avg.some((v) => v !== null))) {
      return null;
    }
    return RANGES.find((r) => r.range === history.range)?.empty ?? '';
  });

  protected readonly p95Note = computed(() => {
    const history = this.history();
    return history && P95_NOTE[history.statsLevel];
  });

  protected readonly panels = computed<Panel[]>(() => {
    const history = this.history();
    if (!history) return [];
    const units = this.settings.units();
    const format = this.settings.format();
    const row = (
      id: string,
      label: string,
      { stats }: HistorySeries,
      text: (value: Metric) => string | null,
    ): StatRow => ({
      id,
      label,
      avg: text(stats.avg),
      max: text(stats.max),
      p95: text(stats.p95),
    });
    const percent = (value: Metric) => formatPercent(value);
    return [
      {
        id: 'cpu',
        title: 'CPU',
        scale: PERCENT_SCALE,
        series: lines('Uso', 'cpu', history.cpu),
        stats: [row('cpu', 'Uso', history.cpu, percent)],
      },
      {
        id: 'memory',
        title: 'Memoria',
        scale: bytesScale(units.bytes, history.memoryTotalBytes),
        series: lines('En uso', 'memory', history.memory),
        stats: [row('memory', 'En uso', history.memory, format.bytes)],
      },
      {
        id: 'disk',
        title: 'Disco',
        scale: rateScale(units.bytes),
        series: [
          ...lines('Lectura', 'disk', history.diskRead),
          ...lines('Escritura', 'disk', history.diskWrite, true),
        ],
        stats: [
          row('disk-read', 'Lectura', history.diskRead, format.rate),
          row('disk-write', 'Escritura', history.diskWrite, format.rate),
        ],
      },
      {
        id: 'network',
        title: 'Red',
        scale: networkScale(units),
        series: [
          ...lines('Bajada', 'network', history.networkRx),
          ...lines('Subida', 'network', history.networkTx, true),
        ],
        stats: [
          row('network-rx', 'Bajada', history.networkRx, format.network),
          row('network-tx', 'Subida', history.networkTx, format.network),
        ],
      },
    ];
  });

  /** Dispositivos con datos en el tramo, para los selectores. */
  protected readonly devices = computed(() => {
    const history = this.history();
    return {
      disk: (history?.disks ?? []).map(({ id, mountPoint, label }) => ({
        id,
        name: label ? `${mountPoint} (${label})` : mountPoint,
      })),
      network: (history?.networks ?? []).map(({ id, name }) => ({ id, name })),
    };
  });

  constructor() {
    effect(() => {
      this.minute();
      const [range, disk, network] = [this.range().range, this.disk(), this.network()];
      untracked(() => void this.load(range, disk, network));
    });
  }

  protected retry(): void {
    void this.load(this.range().range, this.disk(), this.network());
  }

  protected choose(kind: 'disk' | 'network', value: string): void {
    this[kind].set(value === '' ? null : Number(value));
  }

  /** Amplía (`factor` < 1) o reduce alrededor del centro de lo que se ve. */
  protected scaleZoom(factor: number): void {
    const { start, end } = this.zoom();
    const span = Math.min(100, Math.max(MIN_ZOOM_SPAN, (end - start) * factor));
    const from = Math.min(100 - span, Math.max(0, (start + end - span) / 2));
    this.zoom.set({ start: from, end: from + span });
  }

  protected resetZoom(): void {
    this.zoom.set(FULL_ZOOM);
  }

  private async load(
    range: HistoryRange,
    disk: number | null,
    network: number | null,
  ): Promise<void> {
    const request = ++this.request;
    const [history, status] = await Promise.allSettled([
      this.service.getHistory(range, disk, network),
      this.service.getHistoryStatus(),
    ]);
    if (request !== this.request) return;
    this.status.set(status.status === 'fulfilled' ? status.value : null);
    if (history.status === 'rejected') {
      this.history.set(null);
      this.error.set(errorText(history.reason));
      return;
    }
    this.error.set(null);
    this.history.set(history.value);
    // Un dispositivo sin datos en este tramo no está en la lista: se vuelve al total.
    const { disks, networks } = history.value;
    if (disk !== null && !disks.some((d) => d.id === disk)) this.disk.set(null);
    if (network !== null && !networks.some((n) => n.id === network)) this.network.set(null);
  }
}
