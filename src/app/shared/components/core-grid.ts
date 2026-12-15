import { Component, computed, input } from '@angular/core';

import { formatPercent } from '../pipes/format';
import { Unavailable } from './unavailable';

/** Mezcla máxima del color de CPU con el fondo: más alta, el texto perdería contraste. */
const MAX_TINT = 40;

interface Core {
  index: number;
  text: string | null;
  tint: string;
  kind: 'P' | 'E' | null;
}

/**
 * Uso de cada procesador lógico. La celda se tiñe según su uso.
 *
 * P o E solo se etiqueta si hay frecuencias base distintas (CPU híbrida): la
 * base mayor es de rendimiento (P) y el resto, de eficiencia (E).
 */
@Component({
  selector: 'sp-core-grid',
  imports: [Unavailable],
  template: `
    <ul class="cores">
      @for (core of cores(); track core.index) {
        <li
          class="cores__cell"
          [class.cores__cell--empty]="core.text === null"
          [style.--sp-core-tint]="core.tint"
        >
          <span class="cores__name">
            CPU {{ core.index }}
            @if (core.kind; as kind) {
              <abbr [title]="kind === 'P' ? 'Núcleo de rendimiento' : 'Núcleo de eficiencia'">{{
                kind
              }}</abbr>
            }
          </span>
          @if (core.text; as text) {
            <span class="cores__value">{{ text }}</span>
          } @else {
            <sp-unavailable class="cores__value" reason="Windows no dio un valor válido" />
          }
        </li>
      }
    </ul>
  `,
  styles: `
    :host {
      display: block;
    }

    .cores {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(5.5rem, 1fr));
      gap: var(--sp-space-1);
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .cores__cell {
      display: flex;
      flex-direction: column;
      padding: var(--sp-space-1) var(--sp-space-2);
      background: color-mix(in srgb, var(--sp-cpu) var(--sp-core-tint), var(--sp-surface));
      border: 1px solid var(--sp-border);
      border-radius: var(--sp-radius-sm);
    }

    .cores__cell--empty {
      border-style: dashed;
    }

    .cores__name {
      display: flex;
      justify-content: space-between;
      font-size: var(--sp-text-xs);
    }

    abbr {
      text-decoration: none;
    }

    .cores__value {
      font-weight: var(--sp-weight-semibold);
      font-variant-numeric: tabular-nums;
    }
  `,
})
export class CoreGrid {
  /** `CpuMetrics.perCorePct`: puede traer huecos o llegar vacío. */
  readonly usage = input.required<readonly (number | null)[]>();
  /** `StaticInfo.logicalCores`: así la cuadrícula no desaparece si `usage` llega vacío. */
  readonly count = input.required<number>();
  /** `StaticInfo.perCoreBaseMhz`; vacío si no se conoce. */
  readonly baseMhz = input<readonly number[]>([]);

  private readonly kinds = computed(() => {
    const base = this.baseMhz();
    const max = Math.max(...base);
    const hybrid = base.length === this.count() && base.some((mhz) => mhz < max);
    return hybrid ? base.map((mhz) => (mhz === max ? ('P' as const) : ('E' as const))) : null;
  });

  protected readonly cores = computed<Core[]>(() =>
    Array.from({ length: this.count() }, (_, index) => {
      const pct = this.usage()[index] ?? null;
      const level = Math.min(Math.max(pct ?? 0, 0), 100);
      return {
        index,
        text: formatPercent(pct, 0),
        tint: `${(level / 100) * MAX_TINT}%`,
        kind: this.kinds()?.[index] ?? null,
      };
    }),
  );
}
