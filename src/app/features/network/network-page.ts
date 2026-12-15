import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista Red: provisional hasta la tarea 3.6. */
@Component({
  selector: 'sp-network-page',
  imports: [PendingView],
  template: `<sp-pending-view title="Red" message="Esta vista llega en la tarea 3.6." />`,
})
export class NetworkPage {}
