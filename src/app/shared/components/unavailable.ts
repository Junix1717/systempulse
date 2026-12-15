import { Component, input } from '@angular/core';

import { NO_DATA } from '../pipes/format';

/**
 * «—» con el motivo por el que no hay dato: en el `title` para el ratón y como
 * texto oculto para los lectores de pantalla.
 */
@Component({
  selector: 'sp-unavailable',
  template: `<span class="sp-unavailable" [title]="reason()"
    ><span aria-hidden="true">{{ dash }}</span
    ><span class="sp-visually-hidden">{{ reason() }}</span></span
  >`,
})
export class Unavailable {
  readonly reason = input.required<string>();
  protected readonly dash = NO_DATA;
}
