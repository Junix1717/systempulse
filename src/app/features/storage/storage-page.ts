import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista Almacenamiento: provisional hasta la tarea 3.6. */
@Component({
  selector: 'sp-storage-page',
  imports: [PendingView],
  template: `<sp-pending-view
    title="Almacenamiento"
    message="Esta vista llega en la tarea 3.6."
  />`,
})
export class StoragePage {}
