import { DOCUMENT } from '@angular/common';
import { Component, computed, inject } from '@angular/core';

import { ThemeMode, ThemeService } from '../../core/theme/theme.service';

interface Swatch {
  token: string;
  label: string;
}

/**
 * Página de muestra del sistema de diseño (tarea 3.1), en `/dev/styleguide`
 * y solo en desarrollo. Enseña todos los tokens y los elementos básicos en el
 * tema elegido; los componentes compartidos de la 3.4 se añadirán aquí.
 */
@Component({
  selector: 'sp-styleguide-page',
  styleUrl: './styleguide-page.scss',
  templateUrl: './styleguide-page.html',
})
export class StyleguidePage {
  protected readonly theme = inject(ThemeService);
  private readonly document = inject(DOCUMENT);

  protected readonly modes: { value: ThemeMode; label: string }[] = [
    { value: 'system', label: 'Sistema' },
    { value: 'light', label: 'Claro' },
    { value: 'dark', label: 'Oscuro' },
  ];

  protected readonly neutrals: Swatch[] = [
    { token: 'bg', label: 'Fondo' },
    { token: 'surface', label: 'Superficie' },
    { token: 'surface-raised', label: 'Superficie elevada' },
    { token: 'surface-hover', label: 'Hover' },
    { token: 'surface-selected', label: 'Seleccionado' },
    { token: 'border', label: 'Borde' },
    { token: 'border-strong', label: 'Borde fuerte' },
    { token: 'text', label: 'Texto' },
    { token: 'muted', label: 'Texto secundario' },
    { token: 'accent', label: 'Acento y foco' },
  ];

  protected readonly resources: Swatch[] = [
    { token: 'cpu', label: 'CPU' },
    { token: 'memory', label: 'Memoria' },
    { token: 'disk', label: 'Disco' },
    { token: 'network', label: 'Red' },
  ];

  protected readonly states: Swatch[] = [
    { token: 'warning', label: 'Aviso' },
    { token: 'danger', label: 'Peligro' },
    { token: 'unavailable', label: 'No disponible' },
    { token: 'grid', label: 'Rejilla de gráficos' },
  ];

  protected readonly spacing = [1, 2, 3, 4, 5, 6];

  /** Valor real de cada token en el tema aplicado (se recalcula al cambiarlo). */
  protected readonly values = computed(() => {
    this.theme.resolved();
    const style = this.document.defaultView?.getComputedStyle(this.document.documentElement);
    const all = [...this.neutrals, ...this.resources, ...this.states];
    return Object.fromEntries(
      all.map((s) => [s.token, style?.getPropertyValue(`--sp-${s.token}`).trim() ?? '']),
    );
  });

  /** Puntos de un gráfico de ejemplo; `null` es un hueco, nunca un 0. */
  protected readonly sample = [22, 20, 24, 14, 18, null, null, 16, 12, 20, 15, 17];

  /** Tramos continuos de `sample` como `points` de `<polyline>`. */
  protected readonly segments = computed(() => {
    const step = 200 / (this.sample.length - 1);
    const out: string[] = [];
    let current: string[] = [];
    this.sample.forEach((v, i) => {
      if (v == null) {
        if (current.length) out.push(current.join(' '));
        current = [];
      } else {
        current.push(`${(i * step).toFixed(1)},${v}`);
      }
    });
    if (current.length) out.push(current.join(' '));
    return out;
  });
}
