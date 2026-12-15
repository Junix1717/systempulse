import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista Procesos: provisional hasta la tarea 3.7. */
@Component({
  selector: 'sp-processes-page',
  imports: [PendingView],
  template: `<sp-pending-view title="Procesos" message="Esta vista llega en la tarea 3.7." />`,
})
export class ProcessesPage {}
