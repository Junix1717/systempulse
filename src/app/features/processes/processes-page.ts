import { Component, inject } from '@angular/core';

import { ProcessStore } from '../../core/stores/process.store';
import { PendingView } from '../../shared/components/pending-view';

/**
 * Vista Procesos: provisional hasta la tarea 3.7. Ya abre el stream de
 * procesos al entrar y lo cierra al salir (tarea 3.3).
 */
@Component({
  selector: 'sp-processes-page',
  imports: [PendingView],
  providers: [ProcessStore],
  template: `
    <sp-pending-view title="Procesos" message="Esta vista llega en la tarea 3.7." />
    @if (store.error(); as error) {
      <p class="status" data-testid="processes-error">Procesos no disponibles: {{ error }}</p>
    } @else {
      <p class="status sp-numeric">
        Procesos en ejecución:
        <output data-testid="processes-count">{{ store.processes()?.length ?? '—' }}</output>
        · stream:
        <output data-testid="processes-stream-id">{{ store.streamId() ?? '—' }}</output>
      </p>
    }
  `,
  styles: `
    .status {
      margin: 0;
      padding: 0 var(--sp-space-5);
      color: var(--sp-muted);
    }
  `,
})
export class ProcessesPage {
  protected readonly store = inject(ProcessStore);
}
