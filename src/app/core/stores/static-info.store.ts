import { Injectable, inject, signal } from '@angular/core';

import type { StaticInfo } from '../generated/StaticInfo';
import { TelemetryService, errorText } from '../tauri/telemetry.service';

/** Datos del equipo que no cambian mientras la app está abierta. */
@Injectable({ providedIn: 'root' })
export class StaticInfoStore {
  private readonly telemetry = inject(TelemetryService);
  private readonly _info = signal<StaticInfo | null>(null);
  private readonly _error = signal<string | null>(null);

  /** `null` mientras no han llegado. */
  readonly info = this._info.asReadonly();
  readonly error = this._error.asReadonly();

  private loading: Promise<void> | null = null;

  /** Los pide una sola vez. */
  load(): Promise<void> {
    return (this.loading ??= this.request());
  }

  private async request(): Promise<void> {
    try {
      this._info.set(await this.telemetry.getStaticInfo());
    } catch (err) {
      this._error.set(errorText(err));
    }
  }
}
