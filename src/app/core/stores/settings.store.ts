import { Injectable, computed, effect, inject, signal } from '@angular/core';

import type { Settings } from '../generated/Settings';
import { errorText } from '../tauri/telemetry.service';
import { SettingsService } from '../tauri/settings.service';
import { ThemeService } from '../theme/theme.service';
import { metricFormat } from '../../shared/pipes/format';

/**
 * Los mismos valores por defecto que `Settings::default()` en Rust. Solo valen
 * hasta que responde `get_settings` (o si falla).
 */
export const DEFAULT_SETTINGS: Settings = {
  sampleIntervalMs: 1000,
  theme: 'system',
  byteUnits: 'binary',
  networkUnits: 'bits',
  storeIntervalMs: 5000,
  rawRetentionHours: 48,
  minuteRetentionDays: 30,
  hourRetentionDays: 365,
};

/**
 * Ajustes del usuario (tarea 3.9). Los carga el shell al arrancar; los cambios
 * se guardan en `settings.json` y se aplican al momento, sin reiniciar:
 *
 * - el intervalo y los del historial, en el backend, desde la siguiente muestra;
 * - el tema, en `ThemeService`;
 * - las unidades, en `format`, que las vistas leen dentro de sus `computed`.
 */
@Injectable({ providedIn: 'root' })
export class SettingsStore {
  private readonly service = inject(SettingsService);
  private readonly theme = inject(ThemeService);

  private readonly _settings = signal<Settings>(DEFAULT_SETTINGS);
  private readonly _loaded = signal(false);
  private readonly _saving = signal(false);
  private readonly _error = signal<string | null>(null);

  /** Los ajustes en vigor (los guardados, o los de por defecto hasta cargarlos). */
  readonly settings = this._settings.asReadonly();
  readonly loaded = this._loaded.asReadonly();
  /** `true` mientras se guarda un cambio. */
  readonly saving = this._saving.asReadonly();
  /** Por qué falló la última carga o el último guardado. */
  readonly error = this._error.asReadonly();

  readonly intervalMs = computed(() => this._settings().sampleIntervalMs);
  readonly units = computed(
    () => ({ bytes: this._settings().byteUnits, network: this._settings().networkUnits }),
    { equal: (a, b) => a.bytes === b.bytes && a.network === b.network },
  );
  /** Formatos con las unidades elegidas: cambia (y repinta) al elegir otras. */
  readonly format = computed(() => metricFormat(this.units()));

  private loading: Promise<void> | null = null;
  /** Cola de guardados: uno termina antes de que empiece el siguiente. */
  private queue: Promise<unknown> = Promise.resolve();

  constructor() {
    effect(() => this.theme.mode.set(this._settings().theme));
  }

  /** Carga los ajustes una sola vez. Si falla, siguen los de por defecto. */
  load(): Promise<void> {
    return (this.loading ??= this.fetch());
  }

  private async fetch(): Promise<void> {
    try {
      this._settings.set(await this.service.getSettings());
      this._loaded.set(true);
    } catch (err) {
      this._error.set(`No se pudieron leer los ajustes: ${errorText(err)}`);
    }
  }

  /**
   * Guarda un cambio. Se aplica sobre los ajustes que haya cuando le toque
   * el turno, así que dos cambios seguidos no se pisan. Devuelve si se guardó;
   * si no, los ajustes no cambian y `error` dice por qué.
   */
  update(change: Partial<Settings>): Promise<boolean> {
    const run = async () => {
      this._saving.set(true);
      try {
        const saved = await this.service.updateSettings({ ...this._settings(), ...change });
        this._settings.set(saved);
        this._error.set(null);
        return true;
      } catch (err) {
        this._error.set(`No se pudo guardar el cambio: ${errorText(err)}`);
        return false;
      } finally {
        this._saving.set(false);
      }
    };
    const result = this.queue.then(run);
    this.queue = result;
    return result;
  }
}
