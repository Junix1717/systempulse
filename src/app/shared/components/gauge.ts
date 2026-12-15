import { Component, computed, input } from '@angular/core';

import { formatPercent } from '../pipes/format';
import { Resource } from './line-segments';
import { Unavailable } from './unavailable';

/** Anillo de porcentaje en SVG propio. El valor va escrito en el centro. */
@Component({
  selector: 'sp-gauge',
  imports: [Unavailable],
  template: `
    <svg viewBox="0 0 100 100" aria-hidden="true" focusable="false">
      <circle class="gauge__track" [class.gauge__track--empty]="arc() === null" [attr.r]="radius" />
      @if (arc(); as length) {
        <circle
          class="gauge__arc"
          pathLength="100"
          [attr.r]="radius"
          [attr.stroke-dasharray]="length < 100 ? length + ' 100' : null"
          [style.stroke]="'var(--sp-' + resource() + ')'"
        />
      }
    </svg>
    <div class="gauge__text">
      @if (text(); as value) {
        <span class="gauge__value">{{ value }}</span>
      } @else {
        <sp-unavailable class="gauge__value" [reason]="reason()" />
      }
      <span class="sp-caption">{{ label() }}</span>
    </div>
  `,
  styles: `
    :host {
      position: relative;
      display: inline-grid;
      width: 7.5rem;
      aspect-ratio: 1;
    }

    svg {
      width: 100%;
      height: 100%;
      /* El arco empieza arriba, no a la derecha. */
      transform: rotate(-90deg);
    }

    circle {
      cx: 50px;
      cy: 50px;
      fill: none;
      stroke-width: 8;
    }

    .gauge__track {
      stroke: var(--sp-grid);
    }

    .gauge__track--empty {
      stroke-dasharray: 4 4;
    }

    .gauge__text {
      position: absolute;
      inset: 0;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
    }

    .gauge__value {
      font-size: var(--sp-text-xl);
      font-weight: var(--sp-weight-semibold);
      font-variant-numeric: tabular-nums;
    }
  `,
})
export class Gauge {
  /** Porcentaje de 0 a 100; `null` si no está disponible. */
  readonly value = input.required<number | null>();
  readonly label = input.required<string>();
  readonly resource = input.required<Resource>();
  /** Por qué no hay valor. */
  readonly reason = input('Sin dato en esta muestra');

  protected readonly radius = 44;
  protected readonly text = computed(() => formatPercent(this.value()));
  /** Parte del anillo que se pinta, de 0 a 100. */
  protected readonly arc = computed(() => {
    const value = this.value();
    return value === null ? null : Math.min(Math.max(value, 0), 100);
  });
}
