import { Component, inject } from '@angular/core';
import { RouterOutlet } from '@angular/router';

import { ThemeService } from './core/theme/theme.service';

/**
 * Componente raíz: aplica el tema y muestra la ruta activa. El shell (sidebar
 * y navegación) llega en la tarea 3.2.
 */
@Component({
  imports: [RouterOutlet],
  selector: 'sp-root',
  template: '<router-outlet />',
})
export class App {
  constructor() {
    // Crear el servicio aplica el tema antes de pintar la primera vista.
    inject(ThemeService);
  }
}
