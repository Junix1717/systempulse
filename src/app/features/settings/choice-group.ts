import { Component, input, output } from '@angular/core';

/** Una opción de un grupo de botones de opción. */
export interface Choice<T> {
  value: T;
  label: string;
  hint?: string;
}

/** La opción pulsada y su control, para poder desmarcarla si no se guarda. */
export interface Picked<T> {
  value: T;
  control: HTMLInputElement;
}

/**
 * Vuelve a marcar la opción guardada del grupo, tras un guardado fallido o
 * cancelado. El navegador ya marcó la pulsada, y `[checked]` no lo corrige solo:
 * su valor no cambió, así que Angular no vuelve a escribirlo.
 */
export function restoreChecked(clicked: HTMLInputElement): void {
  const group = clicked.closest('fieldset');
  for (const input of group?.querySelectorAll('input[type="radio"]') ?? []) {
    const radio = input as HTMLInputElement;
    radio.checked = radio.dataset['saved'] === 'true';
  }
}

/** Un ajuste con una lista corta de valores. Lo que se proyecta va debajo. */
@Component({
  selector: 'sp-choice-group',
  template: `
    <fieldset class="choices" [disabled]="disabled()">
      <legend class="sp-label">{{ legend() }}</legend>
      <div class="choices__options">
        @for (choice of choices(); track choice.value) {
          <label class="choice">
            <input
              type="radio"
              [name]="name()"
              [checked]="choice.value === value()"
              [attr.data-saved]="choice.value === value()"
              [attr.data-testid]="name() + '-' + choice.value"
              (change)="pick(choice.value, $event)"
            />
            <span class="choice__label">{{ choice.label }}</span>
            @if (choice.hint) {
              <span class="choice__hint">{{ choice.hint }}</span>
            }
          </label>
        }
      </div>
      <ng-content />
    </fieldset>
  `,
  styleUrl: './choice-group.scss',
})
export class ChoiceGroup<T extends string | number> {
  readonly legend = input.required<string>();
  /** Nombre del grupo de botones y prefijo de su `data-testid`. */
  readonly name = input.required<string>();
  readonly choices = input.required<readonly Choice<T>[]>();
  /** El valor guardado. */
  readonly value = input.required<T>();
  readonly disabled = input(false);
  readonly picked = output<Picked<T>>();

  protected pick(value: T, event: Event): void {
    this.picked.emit({ value, control: event.target as HTMLInputElement });
  }
}
