import { DestroyRef, Injectable, inject, signal } from '@angular/core';

import type { ProcessMetrics } from '../generated/ProcessMetrics';
import { TelemetryService, errorText } from '../tauri/telemetry.service';

/**
 * Lista de procesos en vivo. El backend solo los recolecta mientras hay un
 * stream que los pide, así que este store **no** es global: se declara en
 * `providers` de la vista, abre el stream al crearse y lo cierra con ella.
 */
@Injectable()
export class ProcessStore {
  private readonly _processes = signal<ProcessMetrics[] | null>(null);
  private readonly _streamId = signal<number | null>(null);
  private readonly _error = signal<string | null>(null);

  /** `null` hasta la primera lista (llega uno o dos ciclos después de abrir). */
  readonly processes = this._processes.asReadonly();
  readonly streamId = this._streamId.asReadonly();
  readonly error = this._error.asReadonly();

  constructor() {
    const stream = inject(TelemetryService).openStream(['processes'], (snapshot) => {
      if (snapshot.processes) this._processes.set(snapshot.processes);
    });
    stream.ready.then(
      (id) => this._streamId.set(id),
      (err: unknown) => this._error.set(errorText(err)),
    );
    inject(DestroyRef).onDestroy(() => {
      stream.close().catch((err: unknown) => {
        console.warn('No se pudo cerrar el stream de procesos:', errorText(err));
      });
    });
  }
}
