import { DOCUMENT } from '@angular/common';
import { Component, computed, inject } from '@angular/core';

import { ThemeMode, ThemeService } from '../../core/theme/theme.service';
import { Chart, ChartSeries } from '../../shared/components/chart';
import { BITS_SCALE, PERCENT_SCALE } from '../../shared/components/chart-scale';
import { CoreGrid } from '../../shared/components/core-grid';
import { DataTable, TableColumn } from '../../shared/components/data-table';
import { Gauge } from '../../shared/components/gauge';
import { Resource, lineSegments } from '../../shared/components/line-segments';
import { MetricCard } from '../../shared/components/metric-card';
import { Unavailable } from '../../shared/components/unavailable';
import { WindowToggle } from '../../shared/components/window-toggle';
import { formatBytes, formatPercent } from '../../shared/pipes/format';
import {
  BitsPipe,
  BytesPipe,
  DurationPipe,
  FrequencyPipe,
  PercentPipe,
  RatePipe,
} from '../../shared/pipes/format-pipes';

interface SampleRow {
  pid: number;
  name: string;
  cpu: number | null;
  memory: number;
}

interface Swatch {
  token: string;
  label: string;
}

/**
 * Página de muestra del sistema de diseño (tareas 3.1 y 3.4), en
 * `/dev/styleguide` y solo en desarrollo. Enseña los tokens, los elementos
 * básicos y los componentes compartidos en el tema elegido. Los valores son
 * ejemplos fijos, no métricas.
 */
@Component({
  selector: 'sp-styleguide-page',
  imports: [
    BitsPipe,
    BytesPipe,
    Chart,
    CoreGrid,
    DataTable,
    DurationPipe,
    FrequencyPipe,
    Gauge,
    MetricCard,
    PercentPipe,
    RatePipe,
    Unavailable,
    WindowToggle,
  ],
  styleUrl: './styleguide-page.scss',
  templateUrl: './styleguide-page.html',
})
export class StyleguidePage {
  protected readonly theme = inject(ThemeService);
  private readonly document = inject(DOCUMENT);

  protected readonly modes: { value: ThemeMode; label: string }[] = [
    { value: 'system', label: 'Sistema' },
    { value: 'light', label: 'Claro' },
    { value: 'dark', label: 'Oscuro' },
  ];

  protected readonly neutrals: Swatch[] = [
    { token: 'bg', label: 'Fondo' },
    { token: 'surface', label: 'Superficie' },
    { token: 'surface-raised', label: 'Superficie elevada' },
    { token: 'surface-hover', label: 'Hover' },
    { token: 'surface-selected', label: 'Seleccionado' },
    { token: 'border', label: 'Borde' },
    { token: 'border-strong', label: 'Borde fuerte' },
    { token: 'text', label: 'Texto' },
    { token: 'muted', label: 'Texto secundario' },
    { token: 'accent', label: 'Acento y foco' },
  ];

  protected readonly resources: Swatch[] = [
    { token: 'cpu', label: 'CPU' },
    { token: 'memory', label: 'Memoria' },
    { token: 'disk', label: 'Disco' },
    { token: 'network', label: 'Red' },
  ];

  protected readonly states: Swatch[] = [
    { token: 'warning', label: 'Aviso' },
    { token: 'danger', label: 'Peligro' },
    { token: 'unavailable', label: 'No disponible' },
    { token: 'grid', label: 'Rejilla de gráficos' },
  ];

  protected readonly spacing = [1, 2, 3, 4, 5, 6];

  /** Valor real de cada token en el tema aplicado (se recalcula al cambiarlo). */
  protected readonly values = computed(() => {
    this.theme.resolved();
    const style = this.document.defaultView?.getComputedStyle(this.document.documentElement);
    const all = [...this.neutrals, ...this.resources, ...this.states];
    return Object.fromEntries(
      all.map((s) => [s.token, style?.getPropertyValue(`--sp-${s.token}`).trim() ?? '']),
    );
  });

  protected readonly cards: {
    title: string;
    resource: Resource;
    value: string;
    secondary: string;
  }[] = [
    { title: 'CPU', resource: 'cpu', value: '23,4 %', secondary: '2,61 GHz' },
    { title: 'Memoria', resource: 'memory', value: '61,0 %', secondary: '9,6 de 15,7 GB' },
    { title: 'Disco', resource: 'disk', value: '12,4 MB/s', secondary: 'Lectura y escritura' },
    { title: 'Red', resource: 'network', value: '8,0 Mbps', secondary: 'Subida y bajada' },
  ];

  protected readonly coreUsage = [0, 12, 35, 100, 64, 8, 3, null, 22, 47, 81, 5];
  protected readonly coreBase = [...Array<number>(4).fill(1700), ...Array<number>(8).fill(1200)];

  /** Serie de ejemplo; `null` es un hueco, nunca un 0. */
  protected readonly sample = [26, 33, 20, 53, 40, null, null, 46, 60, 33, 50, 43];

  /** La misma serie, para el ejemplo de línea punteada. */
  protected readonly segments = lineSegments(this.sample, {
    points: this.sample.length,
    max: 100,
    width: 200,
    height: 30,
  });

  protected readonly percentScale = PERCENT_SCALE;
  protected readonly bitsScale = BITS_SCALE;
  protected readonly chartTimes = Array.from(
    { length: 61 },
    (_, i) => Date.now() - (60 - i) * 1000,
  );
  /** Con un hueco, una muestra suelta en medio y dos muestras de respaldo marcadas. */
  protected readonly cpuChart: ChartSeries[] = [
    {
      name: 'CPU',
      resource: 'cpu',
      values: this.chartTimes.map((_, i) =>
        i >= 25 && i <= 33 && i !== 29 ? null : 35 + 25 * Math.sin(i / 5),
      ),
      marked: this.chartTimes.map((_, i) => i === 45 || i === 46),
    },
  ];
  protected readonly networkChart: ChartSeries[] = [
    {
      name: 'Bajada',
      resource: 'network',
      values: this.chartTimes.map((_, i) => 900_000 + 700_000 * Math.sin(i / 6)),
    },
    {
      name: 'Subida',
      resource: 'network',
      dashed: true,
      values: this.chartTimes.map((_, i) => 250_000 + 150_000 * Math.cos(i / 4)),
    },
  ];

  protected readonly rows: SampleRow[] = Array.from({ length: 500 }, (_, i) => ({
    pid: 4 + i * 4,
    name: `proceso-${i + 1}.exe`,
    cpu: i % 50 === 7 ? null : ((i * 37) % 100) / 10,
    memory: (1 + ((i * 53) % 400)) * 1024 ** 2,
  }));
  protected readonly rowId = (row: SampleRow) => row.pid;
  protected readonly columns: TableColumn<SampleRow>[] = [
    { key: 'name', label: 'Nombre', text: (r) => r.name, sortValue: (r) => r.name },
    {
      key: 'pid',
      label: 'PID',
      numeric: true,
      width: '6rem',
      text: (r) => String(r.pid),
      sortValue: (r) => r.pid,
    },
    {
      key: 'cpu',
      label: 'CPU',
      numeric: true,
      width: '6rem',
      text: (r) => formatPercent(r.cpu),
      sortValue: (r) => r.cpu,
    },
    {
      key: 'memory',
      label: 'Memoria',
      numeric: true,
      width: '8rem',
      text: (r) => formatBytes(r.memory),
      sortValue: (r) => r.memory,
    },
  ];
}
