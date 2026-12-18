import { DOCUMENT } from '@angular/common';
import { DestroyRef, Injectable, computed, effect, inject, signal } from '@angular/core';

import { setWindowTheme } from '../tauri/window-theme';

/** Lo que elige el usuario. */
export type ThemeMode = 'system' | 'light' | 'dark';
/** El tema que se aplica de verdad. */
export type ResolvedTheme = 'light' | 'dark';

const DARK_QUERY = '(prefers-color-scheme: dark)';

/**
 * Tema claro u oscuro de la interfaz (tarea 3.1).
 *
 * - En modo `system` sigue a Windows (`prefers-color-scheme`) y cambia en
 *   cuanto Windows cambia.
 * - Aplica el tema poniendo `data-theme` en `<html>`: los tokens de
 *   `src/styles/_tokens.scss` cuelgan de ese atributo.
 * - Sincroniza la barra de título nativa (D8).
 *
 * El modo elegido se guarda en `settings.json`: `SettingsStore` lo pone aquí
 * al cargar los ajustes y cada vez que el usuario lo cambia (tarea 3.9).
 */
@Injectable({ providedIn: 'root' })
export class ThemeService {
  private readonly document = inject(DOCUMENT);
  private readonly media = this.document.defaultView?.matchMedia?.(DARK_QUERY) ?? null;
  private readonly systemDark = signal(this.media?.matches ?? false);

  /** El modo elegido. */
  readonly mode = signal<ThemeMode>('system');

  /** El tema aplicado. */
  readonly resolved = computed<ResolvedTheme>(() => {
    const mode = this.mode();
    if (mode !== 'system') return mode;
    return this.systemDark() ? 'dark' : 'light';
  });

  constructor() {
    const onChange = (event: MediaQueryListEvent) => this.systemDark.set(event.matches);
    this.media?.addEventListener('change', onChange);
    inject(DestroyRef).onDestroy(() => this.media?.removeEventListener('change', onChange));

    effect(() => {
      this.document.documentElement.dataset['theme'] = this.resolved();
    });

    // La barra nativa recibe el modo, no el tema resuelto: en `system`, Windows
    // la cambia solo aunque la app no esté atenta.
    effect(() => {
      const mode = this.mode();
      setWindowTheme(mode).catch((err: unknown) => {
        console.warn('No se pudo cambiar el tema de la barra de título', err);
      });
    });
  }
}
