import { Component, input, model } from '@angular/core';

/** Una ventana de tiempo que se puede elegir. */
export interface TimeWindow {
  label: string;
  ms: number;
}

/** 60 s, o los 5 min que guarda el ring buffer (ADR 0006). */
export const TIME_WINDOWS: readonly TimeWindow[] = [
  { label: '60 s', ms: 60_000 },
  { label: '5 min', ms: 300_000 },
];

/** Botones para elegir cuánto tiempo muestra un gráfico. */
@Component({
  selector: 'sp-window-toggle',
  template: `
    <div class="toggle" role="group" [attr.aria-label]="label()">
      @for (option of options(); track option.ms) {
        <button
          type="button"
          class="toggle__option"
          [attr.aria-pressed]="option.ms === value()"
          [attr.data-window]="option.ms"
          (click)="value.set(option.ms)"
        >
          {{ option.label }}
        </button>
      }
    </div>
  `,
  styles: `
    .toggle {
      display: inline-flex;
      border: 1px solid var(--sp-border);
      border-radius: var(--sp-radius-sm);
      overflow: hidden;
    }

    .toggle__option {
      padding: 0 var(--sp-space-3);
      min-height: calc(var(--sp-control-height) - 0.5rem);
      background: none;
      border: 0;
      color: var(--sp-muted);
      font: inherit;
      font-size: var(--sp-text-sm);
      cursor: pointer;

      &:hover {
        background: var(--sp-surface-hover);
      }

      &[aria-pressed='true'] {
        background: var(--sp-surface-selected);
        color: var(--sp-text);
      }
    }
  `,
})
export class WindowToggle {
  /** Qué controla, para lectores de pantalla. */
  readonly label = input.required<string>();
  readonly options = input(TIME_WINDOWS);
  /** Ancho elegido, en ms. */
  readonly value = model(TIME_WINDOWS[0].ms);
}
