import { Component, inject } from '@angular/core';
import { RouterOutlet } from '@angular/router';

import { BackendProbe } from './core/tauri/backend-probe';

/**
 * Componente raíz. Por ahora muestra la comprobación de comunicación con el
 * backend (tarea 1.7). El shell real (sidebar, barra de título, rutas) llega
 * en la Fase 3.
 */
@Component({
  imports: [RouterOutlet],
  selector: 'sp-root',
  styleUrl: './app.scss',
  templateUrl: './app.html',
})
export class App {
  protected readonly probe = inject(BackendProbe);

  constructor() {
    void this.probe.start();
  }
}
