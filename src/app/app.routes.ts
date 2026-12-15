import { isDevMode } from '@angular/core';
import { Routes } from '@angular/router';

export const routes: Routes = [
  {
    path: '',
    pathMatch: 'full',
    loadComponent: () => import('./features/probe/probe-page').then((m) => m.ProbePage),
  },
  {
    // Página de muestra del sistema de diseño (tarea 3.1). Solo en desarrollo:
    // en el build de producción `canMatch` la descarta y su chunk nunca se carga.
    path: 'dev/styleguide',
    canMatch: [() => isDevMode()],
    loadComponent: () =>
      import('./features/styleguide/styleguide-page').then((m) => m.StyleguidePage),
  },
  { path: '**', redirectTo: '' },
];
