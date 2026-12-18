import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';

import type { Settings } from '../generated/Settings';

/**
 * Comandos de los ajustes del usuario (tarea 3.12 en el backend, 3.9 en la
 * interfaz). No guarda estado: eso es cosa de `SettingsStore`.
 */
@Injectable({ providedIn: 'root' })
export class SettingsService {
  /** Los ajustes de `settings.json` (o los valores por defecto). */
  getSettings(): Promise<Settings> {
    return invoke<Settings>('get_settings');
  }

  /**
   * Valida, guarda y aplica los ajustes (el intervalo, en caliente). Rechaza
   * con el motivo si no son válidos o no se pudieron guardar; entonces no
   * cambia nada.
   */
  updateSettings(settings: Settings): Promise<Settings> {
    return invoke<Settings>('update_settings', { settings });
  }
}
