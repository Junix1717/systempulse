import { Injectable, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';

import type { Snapshot } from '../generated/Snapshot';
import type { StaticInfo } from '../generated/StaticInfo';

/**
 * Sonda temporal del puente con el backend (tarea 3.11).
 *
 * - `get_static_info`: llamada simple petición → respuesta.
 * - `subscribe`: el backend envía un snapshot por ciclo por un `Channel` (push,
 *   sin polling).
 *
 * Sirve para verificar el puente en la ventana real por CDP. El
 * `TelemetryService` de la tarea 3.3 la sustituirá como único punto de
 * contacto con Tauri.
 */
@Injectable({ providedIn: 'root' })
export class BackendProbe {
  /** Datos fijos del equipo, o `null` mientras no han llegado. */
  readonly staticInfo = signal<StaticInfo | null>(null);
  /** Último snapshot recibido. */
  readonly snapshot = signal<Snapshot | null>(null);
  /** Snapshots recibidos desde que se abrió el stream. */
  readonly received = signal(0);
  /** Id del stream abierto, para `unsubscribe`. */
  readonly streamId = signal<number | null>(null);
  /** Mensaje de error si el backend no responde (p. ej. fuera de Tauri). */
  readonly error = signal<string | null>(null);

  async start(): Promise<void> {
    try {
      this.staticInfo.set(await invoke<StaticInfo>('get_static_info'));

      const onSnapshot = new Channel<Snapshot>();
      onSnapshot.onmessage = (snapshot) => {
        this.snapshot.set(snapshot);
        this.received.update((n) => n + 1);
      };
      // El parámetro `on_snapshot` del comando Rust se escribe `onSnapshot` en
      // JS: Tauri convierte los nombres de snake_case a camelCase.
      this.streamId.set(await invoke<number>('subscribe', { topics: [], onSnapshot }));
    } catch (err) {
      this.error.set(err instanceof Error ? err.message : String(err));
    }
  }
}
