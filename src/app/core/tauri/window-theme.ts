import { invoke, isTauri } from '@tauri-apps/api/core';

/** Tema de la barra de título nativa: `system` sigue a Windows. */
export type WindowTheme = 'system' | 'light' | 'dark';

/**
 * Cambia el tema de la barra de título nativa (D8) con el comando propio
 * `set_window_theme`.
 *
 * Vive en `core/tauri/`, la única carpeta que importa `@tauri-apps/api`. Fuera
 * de Tauri (`ng serve` en un navegador) no hace nada.
 */
export async function setWindowTheme(theme: WindowTheme): Promise<void> {
  if (!isTauri()) return;
  await invoke('set_window_theme', { theme });
}
