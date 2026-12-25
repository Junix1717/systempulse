import { isDevMode } from '@angular/core';
import { Routes } from '@angular/router';

import { Shell } from './layout/shell';
import { SECTIONS } from './layout/sections';

/** Rutas de las secciones que no están en el MVP: todas a la página común. */
const comingSoon: Routes = SECTIONS.filter((s) => s.comingIn).map((s) => ({
  path: s.path,
  data: { section: s.path },
  loadComponent: () =>
    import('./features/coming-soon/coming-soon-page').then((m) => m.ComingSoonPage),
}));

export const routes: Routes = [
  {
    // Página de muestra del sistema de diseño (tarea 3.1). Solo en desarrollo:
    // en el build de producción `canMatch` la descarta y su chunk nunca se carga.
    path: 'dev/styleguide',
    canMatch: [() => isDevMode()],
    loadComponent: () =>
      import('./features/styleguide/styleguide-page').then((m) => m.StyleguidePage),
  },
  {
    // Marco de la app (tarea 3.2). Cada vista se carga aparte (un chunk por vista).
    path: '',
    component: Shell,
    children: [
      { path: '', pathMatch: 'full', redirectTo: 'overview' },
      {
        path: 'overview',
        loadComponent: () =>
          import('./features/overview/overview-page').then((m) => m.OverviewPage),
      },
      {
        path: 'cpu',
        loadComponent: () => import('./features/cpu/cpu-page').then((m) => m.CpuPage),
      },
      {
        path: 'memory',
        loadComponent: () => import('./features/memory/memory-page').then((m) => m.MemoryPage),
      },
      {
        path: 'storage',
        loadComponent: () => import('./features/storage/storage-page').then((m) => m.StoragePage),
      },
      {
        path: 'network',
        loadComponent: () => import('./features/network/network-page').then((m) => m.NetworkPage),
      },
      {
        path: 'processes',
        loadComponent: () =>
          import('./features/processes/processes-page').then((m) => m.ProcessesPage),
      },
      {
        path: 'history',
        loadComponent: () => import('./features/history/history-page').then((m) => m.HistoryPage),
      },
      {
        path: 'settings',
        loadComponent: () =>
          import('./features/settings/settings-page').then((m) => m.SettingsPage),
      },
      ...comingSoon,
    ],
  },
  { path: '**', redirectTo: '' },
];
