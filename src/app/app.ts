import { Component, computed, inject } from '@angular/core';
import { RouterOutlet } from '@angular/router';

import { BackendProbe } from './core/tauri/backend-probe';

/**
 * Componente raíz. Por ahora muestra la sonda del puente con el backend
 * (tarea 3.11). El shell real (sidebar, rutas) llega en la tarea 3.2.
 */
@Component({
  imports: [RouterOutlet],
  selector: 'sp-root',
  styleUrl: './app.scss',
  templateUrl: './app.html',
})
export class App {
  protected readonly probe = inject(BackendProbe);

  /** Uso total de CPU del último snapshot; «—» si no hay dato (nunca 0). */
  protected readonly cpuText = computed(() => {
    const pct = this.probe.snapshot()?.cpu.totalPct;
    return pct == null ? '—' : `${pct.toFixed(1)} %`;
  });

  constructor() {
    void this.probe.start();
  }
}
