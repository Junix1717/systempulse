import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista Memoria: provisional hasta la tarea 3.6. */
@Component({
  selector: 'sp-memory-page',
  imports: [PendingView],
  template: `<sp-pending-view title="Memoria" message="Esta vista llega en la tarea 3.6." />`,
})
export class MemoryPage {}
