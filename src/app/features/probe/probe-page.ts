import { Component, computed, inject } from '@angular/core';

import { BackendProbe } from '../../core/tauri/backend-probe';

/**
 * Página provisional con la sonda del puente con el backend (tarea 3.11).
 * La sustituye la vista Overview en la tarea 3.5.
 */
@Component({
  selector: 'sp-probe-page',
  styleUrl: './probe-page.scss',
  templateUrl: './probe-page.html',
})
export class ProbePage {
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
