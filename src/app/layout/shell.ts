import { DOCUMENT } from '@angular/common';
import { Component, DestroyRef, computed, inject, signal } from '@angular/core';
import { Router, RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';

import { SettingsStore } from '../core/stores/settings.store';
import { StaticInfoStore } from '../core/stores/static-info.store';
import { TelemetryStore } from '../core/stores/telemetry.store';
import { Icon } from '../shared/icons/icon';
import { SECTIONS, Section, sectionForShortcut } from './sections';

/** Por debajo de este ancho la barra lateral se pliega sola (ventana mínima: 960 px). */
const NARROW_QUERY = '(max-width: 1099px)';

/**
 * Marco de la app (tarea 3.2): barra lateral con las 11 secciones y el
 * contenido de la ruta activa.
 *
 * - La barra se pliega a iconos con su botón, y sola en ventanas estrechas.
 * - `Ctrl+1…8` abre las secciones del MVP.
 * - Abre la suscripción de telemetría, única para toda la app (tarea 3.3).
 * - Carga los ajustes del usuario: tema, unidades e intervalo (tarea 3.9).
 */
@Component({
  selector: 'sp-shell',
  imports: [RouterOutlet, RouterLink, RouterLinkActive, Icon],
  templateUrl: './shell.html',
  styleUrl: './shell.scss',
  host: {
    '(document:keydown)': 'onKeydown($event)',
    // Estado del stream, para los scripts de verificación (scripts/verify-*.mjs).
    '[attr.data-stream-id]': 'telemetry.streamId()',
    '[attr.data-received]': 'telemetry.received()',
    '[attr.data-samples]': 'samples()',
    '[attr.data-max-gap-ms]': 'maxGapMs()',
  },
})
export class Shell {
  private readonly router = inject(Router);
  private readonly media = inject(DOCUMENT).defaultView?.matchMedia?.(NARROW_QUERY) ?? null;

  protected readonly sections = SECTIONS;
  protected readonly telemetry = inject(TelemetryStore);

  /** Muestras en las series; lee `revision` porque el buffer no es un signal. */
  protected readonly samples = computed(() => {
    this.telemetry.revision();
    return this.telemetry.series.length;
  });

  /**
   * Mayor separación entre dos muestras seguidas de las series: tras minimizar
   * y restaurar debe seguir siendo de un intervalo (tarea 3.8).
   */
  protected readonly maxGapMs = computed(() => {
    this.telemetry.revision();
    const times = this.telemetry.series.times;
    let max: number | null = null;
    for (let i = 1; i < times.length; i++) {
      const gap = (times.at(i) ?? 0) - (times.at(i - 1) ?? 0);
      max = Math.max(max ?? gap, gap);
    }
    return max;
  });

  private readonly narrow = signal(this.media?.matches ?? false);
  /** Lo que eligió el usuario con el botón; `null` = según el ancho. */
  private readonly userCollapsed = signal<boolean | null>(null);
  protected readonly collapsed = computed(() => this.userCollapsed() ?? this.narrow());

  constructor() {
    void inject(SettingsStore).load();
    void inject(StaticInfoStore).load();
    void this.telemetry.start();

    // Al cruzar el umbral de ancho manda otra vez el ancho, no la última elección.
    const onChange = (event: MediaQueryListEvent) => {
      this.narrow.set(event.matches);
      this.userCollapsed.set(null);
    };
    this.media?.addEventListener('change', onChange);
    inject(DestroyRef).onDestroy(() => this.media?.removeEventListener('change', onChange));
  }

  protected toggle(): void {
    this.userCollapsed.set(!this.collapsed());
  }

  /** Texto del `title`: nombre, atajo y, si no está en el MVP, cuándo llega. */
  protected hint(section: Section): string {
    const parts = [section.label];
    if (section.shortcut !== undefined) parts.push(`Ctrl+${section.shortcut}`);
    if (section.comingIn) parts.push(`Próximamente: ${section.comingIn}`);
    return parts.join(' · ');
  }

  protected onKeydown(event: KeyboardEvent): void {
    if (!event.ctrlKey || event.altKey || event.shiftKey || event.metaKey) return;
    const section = sectionForShortcut(event.key);
    if (!section) return;
    event.preventDefault();
    void this.router.navigate(['/', section.path]);
  }
}
