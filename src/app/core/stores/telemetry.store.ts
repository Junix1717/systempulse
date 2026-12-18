import { Injectable, computed, inject, signal } from '@angular/core';

import type { Snapshot } from '../generated/Snapshot';
import { SeriesGroup } from '../series/series-group';
import { TelemetryService, errorText } from '../tauri/telemetry.service';

/** Muestras por serie: las del ring buffer del backend (5 min a 1 s, ADR 0006). */
export const SERIES_CAPACITY = 300;

/**
 * Un snapshot que llega más de `GAP_FACTOR` intervalos después del anterior (y
 * al menos `MIN_GAP_MS`) indica que faltan muestras: la ventana estuvo
 * minimizada y el backend no envió nada (tarea 3.8). Se rellenan con
 * `get_recent`.
 */
export const GAP_FACTOR = 2.5;
export const MIN_GAP_MS = 1500;

/** Claves de las series de `TelemetryStore.series`. */
export const seriesKey = {
  cpuTotal: 'cpu.total',
  /** 1 en las muestras cuyo uso total salió de `GetSystemTimes` (respaldo); hueco en el resto. */
  cpuFallback: 'cpu.fallback',
  memoryUsedPct: 'memory.usedPct',
  diskTotal: 'disk.total',
  networkTotal: 'network.total',
  diskRead: (id: string) => `disk.${id}.read`,
  diskWrite: (id: string) => `disk.${id}.write`,
  networkRx: (id: string) => `network.${id}.rx`,
  networkTx: (id: string) => `network.${id}.tx`,
} as const;

/** Suma de los valores conocidos; `null` si no hay ninguno (nunca 0). */
function sumKnown(values: (number | null)[]): number | null {
  const known = values.filter((value) => value !== null);
  return known.length ? known.reduce((sum, value) => sum + value, 0) : null;
}

/** Actividad de todos los volúmenes, en bytes/s. */
export function diskTotals({ disks }: Snapshot) {
  const read = sumKnown(disks.map((disk) => disk.readBps));
  const write = sumKnown(disks.map((disk) => disk.writeBps));
  return { read, write, total: sumKnown([read, write]) };
}

/** Tráfico de todas las interfaces activas, en bytes/s. */
export function networkTotals({ networks }: Snapshot) {
  const rx = sumKnown(networks.map((network) => network.rxBps));
  const tx = sumKnown(networks.map((network) => network.txBps));
  return { rx, tx, total: sumKnown([rx, tx]) };
}

function memoryPct({ memory }: Snapshot): number | null {
  return memory.totalBytes > 0 ? (memory.usedBytes / memory.totalBytes) * 100 : null;
}

function seriesValues(snapshot: Snapshot): Map<string, number | null> {
  const values = new Map<string, number | null>([
    [seriesKey.cpuTotal, snapshot.cpu.totalPct],
    [seriesKey.cpuFallback, snapshot.cpu.totalSource === 'systemTimes' ? 1 : null],
    [seriesKey.memoryUsedPct, memoryPct(snapshot)],
    [seriesKey.diskTotal, diskTotals(snapshot).total],
    [seriesKey.networkTotal, networkTotals(snapshot).total],
  ]);
  for (const disk of snapshot.disks) {
    values.set(seriesKey.diskRead(disk.id), disk.readBps);
    values.set(seriesKey.diskWrite(disk.id), disk.writeBps);
  }
  for (const network of snapshot.networks) {
    values.set(seriesKey.networkRx(network.id), network.rxBps);
    values.set(seriesKey.networkTx(network.id), network.txBps);
  }
  return values;
}

/**
 * Métricas en vivo del sistema (CPU, memoria, discos y red), con **una sola
 * suscripción** para toda la app (PHASE3 §8). La abre el shell.
 *
 * Las series no están dentro de un signal, para no copiarlas en cada muestra:
 * quien las dibuje debe leer `revision`, que cambia cuando hay datos nuevos.
 */
@Injectable({ providedIn: 'root' })
export class TelemetryStore {
  private readonly telemetry = inject(TelemetryService);
  private readonly _latest = signal<Snapshot | null>(null);
  private readonly _revision = signal(0);
  private readonly _received = signal(0);
  private readonly _streamId = signal<number | null>(null);
  private readonly _error = signal<string | null>(null);

  /** Último snapshot, o `null` si aún no hay ninguno. */
  readonly latest = this._latest.asReadonly();
  /** Cambia cada vez que `series` tiene datos nuevos. */
  readonly revision = this._revision.asReadonly();
  /** Snapshots recibidos por el stream (sin contar la precarga). */
  readonly received = this._received.asReadonly();
  /** Id del stream abierto. */
  readonly streamId = this._streamId.asReadonly();
  /** Por qué no hay datos en vivo, si el backend no responde. */
  readonly error = this._error.asReadonly();

  readonly series = new SeriesGroup(SERIES_CAPACITY);

  readonly cpuTotalPct = computed(() => this._latest()?.cpu.totalPct ?? null);
  readonly memoryUsedPct = computed(() => {
    const snapshot = this._latest();
    return snapshot && memoryPct(snapshot);
  });

  /** Snapshots en vivo que esperan a que termine una precarga. */
  private pending: Snapshot[] | null = [];
  private starting: Promise<void> | null = null;
  /** `tsMs` de la última muestra y separación con la anterior, para ver huecos. */
  private lastTs: number | null = null;
  private spacing: number | null = null;

  /** Abre el stream y precarga el historial reciente, una sola vez. */
  start(): Promise<void> {
    return (this.starting ??= this.connect());
  }

  /**
   * Se suscribe **antes** de pedir el historial: al revés se perderían las
   * muestras tomadas entre las dos llamadas. Las que lleguen por las dos vías
   * se reconocen por su `tsMs`.
   */
  private async connect(): Promise<void> {
    const stream = this.telemetry.openStream([], (snapshot) => this.onLive(snapshot));
    try {
      this._streamId.set(await stream.ready);
    } catch (err) {
      this._error.set(errorText(err));
      return;
    }
    await this.backfill();
  }

  private onLive(snapshot: Snapshot): void {
    this._received.update((n) => n + 1);
    if (this.pending) {
      this.pending.push(snapshot);
    } else if (this.isAfterGap(snapshot.tsMs)) {
      this.pending = [snapshot];
      void this.backfill();
    } else {
      this.ingest([snapshot]);
    }
  }

  /** Si el reloj retrocede la diferencia es negativa: no cuenta como hueco. */
  private isAfterGap(tsMs: number): boolean {
    if (this.lastTs === null || this.spacing === null) return false;
    return tsMs - this.lastTs > Math.max(GAP_FACTOR * this.spacing, MIN_GAP_MS);
  }

  /**
   * Añade las muestras del ring buffer del backend que faltan en las series y
   * después los snapshots en vivo que esperaban. Sirve para la precarga al
   * arrancar y para rellenar el hueco al restaurar la ventana.
   */
  private async backfill(): Promise<void> {
    let recent: Snapshot[] = [];
    try {
      recent = await this.telemetry.getRecent();
    } catch (err) {
      // Sin historial queda un hueco en los gráficos, pero los datos en vivo sirven.
      console.warn('No se pudo leer el historial reciente:', errorText(err));
    }
    const have = new Set(this.series.times.toArray());
    const known = new Set(recent.map((snapshot) => snapshot.tsMs));
    const missing = recent.filter((snapshot) => !have.has(snapshot.tsMs));
    const live = (this.pending ?? []).filter((snapshot) => !known.has(snapshot.tsMs));
    this.pending = null;
    this.ingest([...missing, ...live]);
  }

  /**
   * No descarta por fecha: `tsMs` es el reloj de pared y puede retroceder si
   * Windows ajusta la hora; descartar dejaría la interfaz congelada.
   */
  private ingest(snapshots: Snapshot[]): void {
    const last = snapshots.at(-1);
    if (!last) return;
    for (const snapshot of snapshots) {
      this.series.push(snapshot.tsMs, seriesValues(snapshot));
      if (this.lastTs !== null && snapshot.tsMs > this.lastTs) {
        this.spacing = snapshot.tsMs - this.lastTs;
      }
      this.lastTs = snapshot.tsMs;
    }
    this._latest.set(last);
    this._revision.update((n) => n + 1);
  }
}
