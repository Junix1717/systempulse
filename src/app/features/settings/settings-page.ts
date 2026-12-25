import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
  viewChild,
} from '@angular/core';

import type { ByteUnits } from '../../core/generated/ByteUnits';
import type { NetworkUnits } from '../../core/generated/NetworkUnits';
import type { Settings } from '../../core/generated/Settings';
import type { Theme } from '../../core/generated/Theme';
import { SettingsStore } from '../../core/stores/settings.store';
import { SERIES_CAPACITY, TelemetryStore } from '../../core/stores/telemetry.store';
import { TelemetryService, errorText } from '../../core/tauri/telemetry.service';
import { Choice, ChoiceGroup, Picked, restoreChecked } from './choice-group';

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

/** Las mismas opciones que admite el backend (`config::STORE_INTERVALS_MS`…). */
export const STORE_INTERVAL_CHOICES: readonly Choice<number>[] = [
  { value: 1000, label: '1 s' },
  { value: 5000, label: '5 s', hint: 'Por defecto' },
  { value: 15_000, label: '15 s' },
  { value: 30_000, label: '30 s' },
  { value: 60_000, label: '60 s' },
];

/** Un nivel del historial y cuánto se puede conservar. */
interface RetentionLevel {
  field: 'rawRetentionHours' | 'minuteRetentionDays' | 'hourRetentionDays';
  name: string;
  legend: string;
  choices: readonly Choice<number>[];
  /** Qué se borra al reducirla a `label`. */
  warning: (label: string) => string;
}

export const RETENTION_LEVELS: readonly RetentionLevel[] = [
  {
    field: 'rawRetentionHours',
    name: 'raw-retention',
    legend: 'Conservar los puntos guardados',
    choices: [
      { value: 24, label: '24 horas' },
      { value: 48, label: '48 horas', hint: 'Por defecto' },
      { value: 168, label: '7 días' },
    ],
    warning: (label) =>
      `Se borrarán los puntos de hace más de ${label}. Sus resúmenes por minuto y por hora se conservan.`,
  },
  {
    field: 'minuteRetentionDays',
    name: 'minute-retention',
    legend: 'Conservar los resúmenes por minuto (rangos de 24 horas y 7 días)',
    choices: [
      { value: 7, label: '7 días', hint: 'Estadísticas de 30 días menos precisas' },
      { value: 30, label: '30 días', hint: 'Por defecto' },
      { value: 90, label: '90 días' },
    ],
    warning: (label) =>
      `Se borrarán los resúmenes por minuto de hace más de ${label}. Los resúmenes por hora se conservan.`,
  },
  {
    field: 'hourRetentionDays',
    name: 'hour-retention',
    legend: 'Conservar los resúmenes por hora (rango de 30 días)',
    choices: [
      { value: 90, label: '90 días' },
      { value: 365, label: '365 días', hint: 'Por defecto' },
    ],
    warning: (label) => `Se borrará todo el historial de hace más de ${label}.`,
  },
];

/** Una reducción de la retención que espera confirmación. */
interface PendingRetention {
  level: RetentionLevel;
  value: number;
  label: string;
  control: HTMLInputElement;
}

/** Cada cuánto se vuelve a leer el tamaño del historial. */
const SIZE_REFRESH_MS = 10_000;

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
 * Vista Configuración: intervalo de muestreo, tema y unidades (tarea 3.9), e
 * intervalo, retención y tamaño del historial (tarea 4.7).
 * Cada cambio se guarda en `settings.json` y se aplica al momento, sin
 * reiniciar (`SettingsStore`). Reducir la retención borra datos, así que antes
 * pide confirmación.
 */
@Component({
  selector: 'sp-settings-page',
  imports: [ChoiceGroup],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.scss',
})
export class SettingsPage {
  protected readonly store = inject(SettingsStore);
  protected readonly settings = this.store.settings;

  protected readonly themes = THEME_CHOICES;
  protected readonly byteUnits = BYTE_CHOICES;
  protected readonly networkUnits = NETWORK_CHOICES;
  protected readonly storeIntervals = STORE_INTERVAL_CHOICES;
  protected readonly retention = RETENTION_LEVELS;

  private readonly telemetryService = inject(TelemetryService);
  private readonly telemetry = inject(TelemetryStore);

  /** El aviso sale de los snapshots: minimizada no se consulta (3.8). */
  private readonly sizeTick = computed(() => {
    const latest = this.telemetry.latest();
    return latest && Math.floor(latest.tsMs / SIZE_REFRESH_MS);
  });
  private readonly sizeBytes = signal<number | null>(null);
  protected readonly sizeError = signal<string | null>(null);
  protected readonly size = computed(() => this.store.format().bytes(this.sizeBytes()));

  protected readonly pending = signal<PendingRetention | null>(null);
  private readonly cancelButton = viewChild<ElementRef<HTMLButtonElement>>('cancel');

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

  constructor() {
    effect(() => {
      this.sizeTick();
      untracked(() => void this.readSize());
    });
    // Al pedir confirmación, el foco va a la opción que no borra nada.
    effect(() => this.cancelButton()?.nativeElement.focus());
  }

  protected chooseRetention(level: RetentionLevel, { value, control }: Picked<number>): void {
    if (value >= this.settings()[level.field]) {
      void this.choose({ [level.field]: value }, control);
      return;
    }
    this.dropPending(control);
    this.saved.set(false);
    const label = level.choices.find((choice) => choice.value === value)?.label ?? String(value);
    this.pending.set({ level, value, label, control });
  }

  protected confirmRetention(): void {
    const pending = this.pending();
    if (!pending) return;
    this.pending.set(null);
    pending.control.focus();
    void this.choose({ [pending.level.field]: pending.value }, pending.control);
  }

  protected cancelRetention(): void {
    const control = this.pending()?.control;
    this.dropPending();
    control
      ?.closest('fieldset')
      ?.querySelector<HTMLInputElement>('input[type="radio"]:checked')
      ?.focus();
  }

  /** Descarta la confirmación abierta; si es de otro grupo que `clicked`, lo desmarca. */
  private dropPending(clicked?: HTMLInputElement): void {
    const control = this.pending()?.control;
    if (control && control.name !== clicked?.name) restoreChecked(control);
    this.pending.set(null);
  }

  private async readSize(): Promise<void> {
    try {
      this.sizeBytes.set(await this.telemetryService.getHistorySize());
      this.sizeError.set(null);
    } catch (err) {
      this.sizeBytes.set(null);
      this.sizeError.set(errorText(err));
    }
  }

  protected async choose(change: Partial<Settings>, control: HTMLInputElement): Promise<void> {
    this.dropPending(control);
    this.saved.set(false);
    const ok = await this.store.update(change);
    this.saved.set(ok);
    if (!ok) restoreChecked(control);
  }
}
