import { Component } from '@angular/core';

import { PendingView } from '../../shared/components/pending-view';

/** Vista Configuración: provisional hasta la tarea 3.9. */
@Component({
  selector: 'sp-settings-page',
  imports: [PendingView],
  template: `<sp-pending-view title="Configuración" message="Esta vista llega en la tarea 3.9." />`,
})
export class SettingsPage {}
