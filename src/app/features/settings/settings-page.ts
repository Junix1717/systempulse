import { Component, computed, inject, signal } from '@angular/core';

import type { ByteUnits } from '../../core/generated/ByteUnits';
import type { NetworkUnits } from '../../core/generated/NetworkUnits';
import type { Settings } from '../../core/generated/Settings';
import type { Theme } from '../../core/generated/Theme';
import { SettingsStore } from '../../core/stores/settings.store';
import { SERIES_CAPACITY } from '../../core/stores/telemetry.store';

/** Una opción de un grupo de botones de opción. */
export interface Choice<T> {
  value: T;
  label: string;
  hint?: string;
}

/** Intervalos que se ofrecen (el backend acepta de 500 ms a 5 s, ADR 0006). */
export const INTERVAL_CHOICES: readonly Choice<number>[] = [
  { value: 500, label: '0,5 s' },
  { value: 1000, label: '1 s', hint: 'Por defecto' },
  { value: 2000, label: '2 s' },
  { value: 5000, label: '5 s' },
];

export const THEME_CHOICES: readonly Choice<Theme>[] = [
  { value: 'system', label: 'Sistema', hint: 'Sigue a Windows' },
  { value: 'light', label: 'Claro' },
  { value: 'dark', label: 'Oscuro' },
];

export const BYTE_CHOICES: readonly Choice<ByteUnits>[] = [
  { value: 'binary', label: 'Binarias', hint: '1 GB = 1024³ bytes, como Windows' },
  { value: 'decimal', label: 'Decimales', hint: '1 GB = 1000³ bytes' },
];

export const NETWORK_CHOICES: readonly Choice<NetworkUnits>[] = [
  { value: 'bits', label: 'Bits por segundo', hint: 'Kbps, Mbps, como el Administrador de tareas' },
  { value: 'bytes', label: 'Bytes por segundo', hint: 'KB/s, MB/s' },
];

/** `1500` → «1,5 s». */
export function formatSeconds(ms: number): string {
  return `${(ms / 1000).toLocaleString('es', { maximumFractionDigits: 1 })} s`;
}

/** Cuánto historial reciente cabe en las series con un intervalo: «5 min» a 1 s. */
export function historySpan(intervalMs: number): string {
  const seconds = (SERIES_CAPACITY * intervalMs) / 1000;
  return seconds < 60
    ? `${seconds} s`
    : `${(seconds / 60).toLocaleString('es', { maximumFractionDigits: 1 })} min`;
}

/**
 * Tras un guardado fallido, vuelve a marcar la opción guardada del grupo. El
 * navegador ya marcó la pulsada, y `[checked]` no lo corrige solo: su valor no
 * cambió, así que Angular no vuelve a escribirlo.
 */
function restoreChecked(clicked: HTMLInputElement): void {
  const group = clicked.closest('fieldset');
  for (const input of group?.querySelectorAll('input[type="radio"]') ?? []) {
    const radio = input as HTMLInputElement;
    radio.checked = radio.dataset['saved'] === 'true';
  }
}

/**
 * Vista Configuración (tarea 3.9): intervalo de muestreo, tema y unidades.
 * Cada cambio se guarda en `settings.json` y se aplica al momento, sin
 * reiniciar (`SettingsStore`).
 */
@Component({
  selector: 'sp-settings-page',
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.scss',
})
export class SettingsPage {
  protected readonly store = inject(SettingsStore);
  protected readonly settings = this.store.settings;

  protected readonly themes = THEME_CHOICES;
  protected readonly byteUnits = BYTE_CHOICES;
  protected readonly networkUnits = NETWORK_CHOICES;

  /** Los intervalos de la lista y, si el archivo trae otro, también ese. */
  protected readonly intervals = computed<readonly Choice<number>[]>(() => {
    const current = this.settings().sampleIntervalMs;
    if (INTERVAL_CHOICES.some((choice) => choice.value === current)) return INTERVAL_CHOICES;
    return [
      ...INTERVAL_CHOICES,
      { value: current, label: formatSeconds(current), hint: 'Personalizado' },
    ].sort((a, b) => a.value - b.value);
  });

  protected readonly history = computed(() => historySpan(this.settings().sampleIntervalMs));

  private readonly saved = signal(false);

  protected readonly status = computed(() => {
    if (this.store.saving()) return 'Guardando…';
    return this.saved() ? 'Cambios guardados. Se aplican sin reiniciar.' : '';
  });

  protected async choose(change: Partial<Settings>, event: Event): Promise<void> {
    this.saved.set(false);
    const ok = await this.store.update(change);
    this.saved.set(ok);
    if (!ok) restoreChecked(event.target as HTMLInputElement);
  }
}
