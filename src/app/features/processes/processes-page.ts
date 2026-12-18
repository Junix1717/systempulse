import { Component, computed, inject, resource, signal } from '@angular/core';

import type { ProcessMetrics } from '../../core/generated/ProcessMetrics';
import { ProcessStore } from '../../core/stores/process.store';
import { TelemetryService, errorText } from '../../core/tauri/telemetry.service';
import { DataTable, RowId, TableColumn, TableSort } from '../../shared/components/data-table';
import { Unavailable } from '../../shared/components/unavailable';
import { SettingsStore } from '../../core/stores/settings.store';
import { MetricFormat, formatPercent, metricFormat } from '../../shared/pipes/format';

/** Columnas de la tabla, en el orden del Administrador de tareas. */
export function processColumns(
  format: MetricFormat = metricFormat(),
): readonly TableColumn<ProcessMetrics>[] {
  return [
    { key: 'name', label: 'Nombre', text: (p) => p.name, sortValue: (p) => p.name },
    {
      key: 'pid',
      label: 'PID',
      numeric: true,
      width: '5.5rem',
      text: (p) => String(p.pid),
      sortValue: (p) => p.pid,
    },
    {
      key: 'cpu',
      label: 'CPU',
      numeric: true,
      width: '5.5rem',
      text: (p) => formatPercent(p.cpuPct),
      sortValue: (p) => p.cpuPct,
    },
    {
      key: 'memory',
      label: 'Memoria',
      numeric: true,
      width: '7.5rem',
      text: (p) => format.bytes(p.memoryBytes),
      sortValue: (p) => p.memoryBytes,
    },
  ];
}

/**
 * Búsqueda por nombre (sin distinguir mayúsculas) o por PID: si el texto son
 * solo cifras, también vale el PID que empieza por ellas.
 */
export function matchesQuery(process: ProcessMetrics, query: string): boolean {
  const text = query.trim().toLowerCase();
  if (!text) return true;
  if (/^\d+$/.test(text) && String(process.pid).startsWith(text)) return true;
  return process.name.toLowerCase().includes(text);
}

const startFormat = new Intl.DateTimeFormat('es', { dateStyle: 'short', timeStyle: 'medium' });

/** Hora de inicio en la zona horaria local; `null` sin dato. */
export function formatStart(ms: number | null): string | null {
  return ms === null ? null : startFormat.format(ms);
}

/**
 * Vista Procesos (tarea 3.7): tabla virtualizada con búsqueda y orden, y el
 * detalle del proceso elegido. Es la única vista que pide procesos: su
 * `ProcessStore` abre el stream al entrar y lo cierra al salir.
 */
@Component({
  selector: 'sp-processes-page',
  imports: [DataTable, Unavailable],
  providers: [ProcessStore],
  // Para los scripts de verificación (`verify-stream.mjs`, `verify-processes.mjs`).
  host: {
    '[attr.data-stream-id]': 'store.streamId()',
    '[attr.data-count]': 'store.processes()?.length',
  },
  styleUrl: './processes-page.scss',
  templateUrl: './processes-page.html',
})
export class ProcessesPage {
  private readonly telemetry = inject(TelemetryService);
  protected readonly store = inject(ProcessStore);

  private readonly settings = inject(SettingsStore);
  protected readonly columns = computed(() => processColumns(this.settings.format()));
  protected readonly rowId = (process: ProcessMetrics): RowId => process.pid;
  protected readonly query = signal('');
  protected readonly sort = signal<TableSort | null>({ key: 'cpu', direction: 'desc' });
  protected readonly selected = signal<RowId | null>(null);

  protected readonly rows = computed(() => {
    const query = this.query();
    return (this.store.processes() ?? []).filter((process) => matchesQuery(process, query));
  });

  protected readonly summary = computed(() => {
    const all = this.store.processes();
    if (all === null) return null;
    const shown = this.rows().length;
    return shown === all.length ? `${all.length} procesos` : `${shown} de ${all.length} procesos`;
  });

  protected readonly emptyText = computed(() => {
    if (this.store.processes() === null) return 'Esperando la primera lista de procesos';
    return this.query().trim() ? `Ningún proceso coincide con «${this.query().trim()}»` : '';
  });

  private readonly selectedPid = computed(() => {
    const pid = this.selected();
    return typeof pid === 'number' ? pid : undefined;
  });

  /** Consumo en vivo del elegido; `null` si ya no está en la lista (terminó). */
  protected readonly live = computed(
    () => this.store.processes()?.find(({ pid }) => pid === this.selectedPid()) ?? null,
  );

  /** Detalle bajo demanda: se pide una vez cada vez que cambia el elegido. */
  protected readonly detail = resource({
    params: () => this.selectedPid(),
    loader: ({ params: pid }) => this.telemetry.getProcessDetail(pid),
  });

  protected readonly detailError = computed(() => {
    const error = this.detail.error();
    return error ? errorText(error) : null;
  });

  /** Proceso padre, con su nombre si sigue en la lista. */
  protected readonly parent = computed(() => {
    const detail = this.detail.hasValue() ? this.detail.value() : null;
    const pid = detail?.parentPid ?? null;
    if (pid === null) return null;
    return { pid, name: this.store.processes()?.find((p) => p.pid === pid)?.name ?? null };
  });

  protected readonly formatStart = formatStart;
  protected readonly cpu = (process: ProcessMetrics | null) => formatPercent(process?.cpuPct);
  protected readonly memory = (process: ProcessMetrics | null) =>
    this.settings.format().bytes(process?.memoryBytes);

  protected onSearch(event: Event): void {
    this.query.set((event.target as HTMLInputElement).value);
  }
}
