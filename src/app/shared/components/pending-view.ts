import { Component, input } from '@angular/core';

/**
 * Cabecera y aviso de una vista que aún no está construida. No muestra datos
 * (ni reales ni simulados): solo dice en qué tarea llega.
 */
@Component({
  selector: 'sp-pending-view',
  template: `
    <header class="pending__header">
      <h1 class="sp-title">{{ title() }}</h1>
    </header>
    <section class="sp-panel pending__body">
      <p>{{ message() }}</p>
    </section>
  `,
  styles: `
    :host {
      display: block;
      padding: var(--sp-space-5);
    }

    .pending__header {
      margin-bottom: var(--sp-space-4);
    }

    .pending__body {
      max-width: 40rem;
      color: var(--sp-muted);
    }
  `,
})
export class PendingView {
  readonly title = input.required<string>();
  readonly message = input.required<string>();
}
