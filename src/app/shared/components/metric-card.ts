import { Component, input } from '@angular/core';

import { Resource } from './line-segments';
import { Sparkline } from './sparkline';
import { Unavailable } from './unavailable';

/**
 * Tarjeta de un recurso: título, valor principal, línea secundaria y
 * minigráfico. Los valores llegan ya formateados (`shared/pipes/format.ts`).
 */
@Component({
  selector: 'sp-metric-card',
  imports: [Sparkline, Unavailable],
  host: { class: 'sp-panel' },
  template: `
    <h2 class="sp-label card__title">{{ title() }}</h2>
    <p class="sp-value" [style.color]="'var(--sp-' + resource() + ')'">
      @if (value(); as text) {
        {{ text }}
      } @else {
        <sp-unavailable [reason]="reason()" />
      }
    </p>
    <p class="sp-caption sp-numeric card__secondary">{{ secondary() }}</p>
    <sp-sparkline [values]="series()" [resource]="resource()" [max]="max()" [points]="points()" />
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      gap: var(--sp-space-1);
      min-width: 0;
    }

    .card__title {
      font-weight: var(--sp-weight-regular);
    }

    /* Ocupa su línea aunque esté vacía, para que las tarjetas no salten. */
    .card__secondary {
      min-height: calc(1em * var(--sp-leading));
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  `,
})
export class MetricCard {
  readonly title = input.required<string>();
  readonly resource = input.required<Resource>();
  /** Valor principal con su unidad, o `null` si no está disponible. */
  readonly value = input.required<string | null>();
  /** Por qué no hay valor. */
  readonly reason = input('Sin dato en esta muestra');
  readonly secondary = input('');
  readonly series = input.required<readonly (number | null)[]>();
  /** Ver `Sparkline`. */
  readonly max = input<number | null>(null);
  readonly points = input(60);
}
