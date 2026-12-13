import { Component } from '@angular/core';
import { RouterOutlet } from '@angular/router';

/**
 * Componente raíz. Por ahora es un marcador mínimo que confirma que Angular
 * se carga dentro de la ventana de Tauri (tarea 1.4). El shell real
 * (sidebar, barra de título, rutas) llega en la Fase 3.
 */
@Component({
  imports: [RouterOutlet],
  selector: 'sp-root',
  styleUrl: './app.scss',
  templateUrl: './app.html',
})
export class App {}
