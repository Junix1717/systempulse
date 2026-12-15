import { Component, computed, input } from '@angular/core';

import { Resource, lineSegments } from './line-segments';

const WIDTH = 200;
const HEIGHT = 40;

/**
 * Minigráfico de una serie, en SVG propio: hay varios a la vez y una instancia
 * de ECharts por tarjeta costaría demasiada memoria (D7).
 *
 * Es decorativo (`aria-hidden`): el valor actual está escrito a su lado.
 */
@Component({
  selector: 'sp-sparkline',
  template: `<svg
    [attr.viewBox]="viewBox"
    preserveAspectRatio="none"
    aria-hidden="true"
    focusable="false"
    [style.stroke]="'var(--sp-' + resource() + ')'"
  >
    @for (points of segments(); track $index) {
      <polyline [attr.points]="points" />
    }
  </svg>`,
  styles: `
    :host {
      display: block;
      height: 2.5rem;
      border-bottom: 1px solid var(--sp-grid);
    }

    svg {
      display: block;
      width: 100%;
      height: 100%;
      /* Que no se corte el trazo en el 0 ni en el máximo. */
      overflow: visible;
    }

    polyline {
      fill: none;
      stroke-width: 1.5;
      stroke-linecap: round;
      stroke-linejoin: round;
      vector-effect: non-scaling-stroke;
    }
  `,
})
export class Sparkline {
  /** De la más antigua a la más nueva; `null` es un hueco. */
  readonly values = input.required<readonly (number | null)[]>();
  readonly resource = input.required<Resource>();
  /** Muestras que caben a lo ancho (60 = un minuto a 1 Hz). */
  readonly points = input(60);
  /** Máximo fijo del eje (100 en porcentajes); `null` lo ajusta a los datos. */
  readonly max = input<number | null>(null);

  protected readonly viewBox = `0 0 ${WIDTH} ${HEIGHT}`;
  protected readonly segments = computed(() => {
    const values = this.values().slice(-this.points());
    const max = this.max() ?? Math.max(0, ...values.map((value) => value ?? 0));
    return lineSegments(values, { points: this.points(), max, width: WIDTH, height: HEIGHT });
  });
}
