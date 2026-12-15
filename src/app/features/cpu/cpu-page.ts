import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista CPU: provisional hasta la tarea 3.6. */
@Component({
  selector: 'sp-cpu-page',
  imports: [PendingView],
  template: `<sp-pending-view title="CPU" message="Esta vista llega en la tarea 3.6." />`,
})
export class CpuPage {}
