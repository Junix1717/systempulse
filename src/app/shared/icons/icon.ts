import { Component, computed, input } from '@angular/core';

import { ICONS, IconName } from './icons';

/**
 * Icono SVG en línea (Fluent UI System Icons, MIT). Toma el color del texto
 * (`currentColor`) y es decorativo: el texto o el `aria-label` del control que
 * lo contiene es lo que lee el lector de pantalla.
 */
@Component({
  selector: 'sp-icon',
  template: `<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false">
    <path [attr.d]="path()" />
  </svg>`,
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      width: 1.25rem;
      height: 1.25rem;
    }

    svg {
      width: 100%;
      height: 100%;
      fill: currentColor;
    }
  `,
})
export class Icon {
  readonly name = input.required<IconName>();
  protected readonly path = computed(() => ICONS[this.name()]);
}
