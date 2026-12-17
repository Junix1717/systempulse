import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';

import { ThemeService } from '../../core/theme/theme.service';
import { NO_DATA } from '../pipes/format';
import { ChartScale } from './chart-scale';
import { CHART_INIT, ECharts, EChartsCoreOption } from './echarts';
import { Resource } from './line-segments';

export interface ChartSeries {
  name: string;
  resource: Resource;
  /** Alineados con `times`; `null` es un hueco. */
  values: readonly (number | null)[];
  /** Distingue dos series del mismo recurso (lectura y escritura). */
  dashed?: boolean;
  /**
   * Muestras que se marcan con un círculo hueco de color de aviso, alineadas
   * con `values` (el uso de CPU que salió de la fuente de respaldo).
   */
  marked?: readonly boolean[];
}

/** Tamaño de la marca de una muestra señalada. */
const MARK_SIZE = 7;

/** Divisiones del eje Y. */
const Y_STEPS = 4;

const timeFormat = new Intl.DateTimeFormat('es', { timeStyle: 'medium' });

/** Índices con dato pero sin vecinos: sin un punto propio no se verían. */
function isolatedPoints(values: readonly (number | null)[]): Set<number> {
  const missing = (i: number) => (values[i] ?? null) === null;
  const isolated = new Set<number>();
  values.forEach((_, i) => {
    if (!missing(i) && missing(i - 1) && missing(i + 1)) isolated.add(i);
  });
  return isolated;
}

/**
 * Gráfico de líneas sobre ECharts (D7). La instancia se crea una vez, cada
 * cambio de los datos o del tema pasa por `setOption` y se libera al destruir
 * el componente.
 */
@Component({
  selector: 'sp-chart',
  template: `
    @if (series().length > 1) {
      <ul class="chart__legend sp-caption">
        @for (item of series(); track item.name) {
          <li>
            <span
              class="chart__key"
              [class.chart__key--dashed]="item.dashed"
              [style.border-color]="'var(--sp-' + item.resource + ')'"
            ></span>
            {{ item.name }}
          </li>
        }
      </ul>
    }
    <div #canvas class="chart__canvas" role="img" [attr.aria-label]="label()"></div>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      height: 15rem;
      min-width: 0;
    }

    .chart__canvas {
      flex: 1;
      min-height: 0;
    }

    .chart__legend {
      display: flex;
      gap: var(--sp-space-4);
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .chart__key {
      display: inline-block;
      width: 1.25rem;
      margin-right: var(--sp-space-1);
      border-top: 2px solid;
      vertical-align: middle;
    }

    .chart__key--dashed {
      border-top-style: dashed;
    }
  `,
})
export class Chart {
  /** Qué muestra, para lectores de pantalla. */
  readonly label = input.required<string>();
  /** Momento de cada muestra, en ms Unix. */
  readonly times = input.required<readonly (number | null)[]>();
  readonly series = input.required<readonly ChartSeries[]>();
  readonly scale = input.required<ChartScale>();
  /** Ancho del eje de tiempo; termina en la muestra más reciente. */
  readonly windowMs = input(60_000);

  private readonly canvas = viewChild.required<ElementRef<HTMLElement>>('canvas');
  private readonly theme = inject(ThemeService);
  private readonly init = inject(CHART_INIT);
  private readonly instance = signal<ECharts | null>(null);

  /** Colores del tema: un canvas no entiende `var(--sp-…)`. */
  private readonly colors = computed(() => {
    this.theme.resolved();
    const style = getComputedStyle(this.canvas().nativeElement);
    return (token: string) => style.getPropertyValue(`--sp-${token}`).trim();
  });

  constructor() {
    const destroyRef = inject(DestroyRef);
    afterNextRender(() => {
      const element = this.canvas().nativeElement;
      const instance = this.init(element);
      const observer = new ResizeObserver(() => instance.resize());
      observer.observe(element);
      destroyRef.onDestroy(() => {
        observer.disconnect();
        instance.dispose();
      });
      this.instance.set(instance);
    });

    effect(() => {
      // `replaceMerge` quita las series que ya no están (un pendrive retirado).
      this.instance()?.setOption(this.option(), { replaceMerge: ['series'] });
    });
  }

  private option(): EChartsCoreOption {
    const times = this.times();
    const scale = this.scale();
    const color = this.colors();
    const end = times.at(-1) ?? Date.now();
    const start = end - this.windowMs();
    const first = times.findIndex((time) => time !== null && time >= start);
    const from = first < 0 ? times.length : first;

    const series = this.series().map((item) => ({
      ...item,
      values: item.values.slice(from),
      marked: item.marked?.slice(from),
    }));
    const peak = series.reduce(
      (max, { values }) => values.reduce<number>((m, value) => Math.max(m, value ?? 0), max),
      0,
    );
    const ceiling = scale.ceiling(peak);
    const text = { color: color('muted'), fontFamily: color('font'), fontSize: 12 };

    return {
      animation: false,
      grid: { left: 80, right: 16, top: 12, bottom: 28, outerBoundsMode: 'none' },
      tooltip: {
        trigger: 'axis',
        confine: true,
        transitionDuration: 0,
        axisPointer: { animation: false, lineStyle: { color: color('border-strong') } },
        backgroundColor: color('surface-raised'),
        borderColor: color('border'),
        textStyle: { ...text, color: color('text') },
        // ECharts escapa los nombres: no se usa un `formatter` propio con HTML.
        valueFormatter: (value: unknown) => scale.format(value as number | null) ?? NO_DATA,
      },
      xAxis: {
        type: 'time',
        min: start,
        max: end,
        axisLine: { lineStyle: { color: color('border') } },
        axisTick: { show: false },
        axisLabel: {
          ...text,
          hideOverlap: true,
          showMinLabel: false,
          showMaxLabel: false,
          formatter: (time: number) => timeFormat.format(time),
        },
        axisPointer: {
          label: { formatter: ({ value }: { value: number }) => timeFormat.format(value) },
        },
        splitLine: { show: false },
      },
      yAxis: {
        type: 'value',
        min: 0,
        max: ceiling,
        interval: ceiling / Y_STEPS,
        axisLabel: { ...text, formatter: (value: number) => scale.format(value) ?? NO_DATA },
        splitLine: { lineStyle: { color: color('grid') } },
      },
      series: series.map(({ name, resource, values, dashed, marked }) => {
        const isolated = isolatedPoints(values);
        const isMarked = (i: number) => (marked?.[i] ?? false) && values[i] !== null;
        const point = (value: number | null, i: number) => [times[from + i], value];
        return {
          id: name,
          name,
          type: 'line',
          data: values.map((value, i) =>
            isMarked(i)
              ? {
                  value: point(value, i),
                  symbol: 'emptyCircle',
                  symbolSize: MARK_SIZE,
                  itemStyle: { color: color('warning') },
                }
              : point(value, i),
          ),
          connectNulls: false,
          showSymbol: isolated.size > 0 || values.some((_, i) => isMarked(i)),
          symbol: 'circle',
          symbolSize: (_: unknown, { dataIndex }: { dataIndex: number }) =>
            isolated.has(dataIndex) ? 3 : 0,
          itemStyle: { color: color(resource) },
          lineStyle: { color: color(resource), width: 1.5, type: dashed ? 'dashed' : 'solid' },
          areaStyle: { color: color(resource), opacity: dashed ? 0 : 0.1 },
          emphasis: { disabled: true },
        };
      }),
    };
  }
}
