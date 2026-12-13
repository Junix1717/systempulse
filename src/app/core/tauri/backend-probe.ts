import { Injectable, signal } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';

/**
 * Comprobación de la comunicación con el backend (tarea 1.7).
 *
 * - `ping`: llamada simple petición → respuesta con `invoke`.
 * - `start_heartbeat`: el backend envía un contador cada segundo por un
 *   `Channel`, el mismo mecanismo de streaming que usará la telemetría.
 *
 * Es temporal: el `TelemetryService` de la tarea 3.3 será el punto de contacto
 * definitivo con Tauri.
 */
@Injectable({ providedIn: 'root' })
export class BackendProbe {
  /** Respuesta de `ping`, o `null` mientras no ha llegado. */
  readonly pong = signal<string | null>(null);
  /** Último valor del contador recibido del backend. */
  readonly tick = signal<number | null>(null);
  /** Mensaje de error si el backend no responde (p. ej. fuera de Tauri). */
  readonly error = signal<string | null>(null);

  async start(): Promise<void> {
    try {
      this.pong.set(await invoke<string>('ping'));

      const onTick = new Channel<number>();
      onTick.onmessage = (value) => this.tick.set(value);
      // El parámetro `on_tick` del comando Rust se escribe `onTick` en JS:
      // Tauri convierte los nombres de snake_case a camelCase.
      await invoke('start_heartbeat', { onTick });
    } catch (err) {
      this.error.set(err instanceof Error ? err.message : String(err));
    }
  }
}
