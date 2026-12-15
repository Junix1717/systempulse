import { Component, computed, inject } from '@angular/core';

import { StaticInfoStore } from '../../core/stores/static-info.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';

/**
 * Página provisional con el estado de la telemetría (tareas 3.11 y 3.3).
 * La sustituye la vista Overview en la tarea 3.5.
 */
@Component({
  selector: 'sp-probe-page',
  styleUrl: './probe-page.scss',
  templateUrl: './probe-page.html',
})
export class ProbePage {
  protected readonly staticInfo = inject(StaticInfoStore);
  protected readonly telemetry = inject(TelemetryStore);

  protected readonly error = computed(() => this.telemetry.error() ?? this.staticInfo.error());

  /** Uso total de CPU del último snapshot; «—» si no hay dato (nunca 0). */
  protected readonly cpuText = computed(() => {
    const pct = this.telemetry.cpuTotalPct();
    return pct == null ? '—' : `${pct.toFixed(1)} %`;
  });

  /** Muestras en las series; lee `revision` porque el buffer no es un signal. */
  protected readonly samples = computed(() => {
    this.telemetry.revision();
    return this.telemetry.series.length;
  });
}
