import { Injectable } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';

import type { History } from '../generated/History';
import type { HistoryRange } from '../generated/HistoryRange';
import type { ProcessDetail } from '../generated/ProcessDetail';
import type { Snapshot } from '../generated/Snapshot';
import type { StaticInfo } from '../generated/StaticInfo';
import type { StoreStatus } from '../generated/StoreStatus';
import type { Topic } from '../generated/Topic';

/** Un stream de snapshots abierto en el backend. */
export interface TelemetryStream {
  /** Id del stream cuando el backend responde; falla si no se pudo abrir. */
  readonly ready: Promise<number>;
  /**
   * Deja de entregar snapshots al momento y cierra el stream en el backend.
   * Se puede llamar antes de que `ready` termine y más de una vez.
   */
  close(): Promise<void>;
}

/**
 * Comandos de telemetría del backend (tarea 3.3). No guarda estado: eso es
 * cosa de los stores (`core/stores/`).
 */
@Injectable({ providedIn: 'root' })
export class TelemetryService {
  getStaticInfo(): Promise<StaticInfo> {
    return invoke<StaticInfo>('get_static_info');
  }

  /** Los últimos snapshots (hasta 5 min a 1 s), del más viejo al más nuevo y sin procesos. */
  getRecent(): Promise<Snapshot[]> {
    return invoke<Snapshot[]>('get_recent');
  }

  /** Ruta, usuario y padre de un proceso; `null` si ya no existe. */
  getProcessDetail(pid: number): Promise<ProcessDetail | null> {
    return invoke<ProcessDetail | null>('get_process_detail', { pid });
  }

  /**
   * El historial guardado de un tramo. `disk` y `network` son el `id` de una unidad
   * o interfaz de una respuesta anterior; `null` pide el total.
   */
  getHistory(
    range: HistoryRange,
    disk: number | null = null,
    network: number | null = null,
  ): Promise<History> {
    return invoke<History>('get_history', { range, disk, network });
  }

  /** Si el historial se está guardando y, si no, por qué. */
  getHistoryStatus(): Promise<StoreStatus> {
    return invoke<StoreStatus>('get_history_status');
  }

  /** Bytes que ocupa el historial en disco. */
  getHistorySize(): Promise<number> {
    return invoke<number>('get_history_size');
  }

  /** Abre un stream: `onSnapshot` recibe un snapshot por ciclo (push, sin polling). */
  openStream(topics: Topic[], onSnapshot: (snapshot: Snapshot) => void): TelemetryStream {
    let closing: Promise<void> | null = null;
    const channel = new Channel<Snapshot>();
    channel.onmessage = (snapshot) => {
      if (!closing) onSnapshot(snapshot);
    };
    // El parámetro `on_snapshot` del comando Rust se escribe `onSnapshot` en
    // JS: Tauri convierte los nombres de snake_case a camelCase.
    const ready = invoke<number>('subscribe', { topics, onSnapshot: channel });

    const close = async () => {
      let id: number;
      try {
        id = await ready;
      } catch {
        return; // No llegó a abrirse (el error ya lo da `ready`): nada que cerrar.
      }
      await invoke<boolean>('unsubscribe', { id });
    };
    return { ready, close: () => (closing ??= close()) };
  }
}

/** Texto de un error de `invoke`: Tauri rechaza con el `String` del comando Rust. */
export function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
