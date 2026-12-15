import { IconName } from '../shared/icons/icons';

/** Una sección de la navegación principal (las 11 del brief, BRIEF §6). */
export interface Section {
  /** Segmento de la ruta. */
  path: string;
  /** Texto de la interfaz (D9: en español). */
  label: string;
  icon: IconName;
  /** Tecla del atajo `Ctrl+<n>`; solo las secciones del MVP tienen. */
  shortcut?: number;
  /** Si no está en el MVP: versión en la que llega. */
  comingIn?: string;
}

/** Orden de la navegación, el del brief. */
export const SECTIONS: readonly Section[] = [
  { path: 'overview', label: 'Vista general', icon: 'overview', shortcut: 1 },
  { path: 'cpu', label: 'CPU', icon: 'cpu', shortcut: 2 },
  { path: 'memory', label: 'Memoria', icon: 'memory', shortcut: 3 },
  { path: 'gpu', label: 'GPU', icon: 'gpu', comingIn: 'v0.3' },
  { path: 'storage', label: 'Almacenamiento', icon: 'storage', shortcut: 4 },
  { path: 'network', label: 'Red', icon: 'network', shortcut: 5 },
  { path: 'processes', label: 'Procesos', icon: 'processes', shortcut: 6 },
  { path: 'history', label: 'Historial', icon: 'history', comingIn: 'Fase 4' },
  { path: 'diagnostics', label: 'Diagnóstico', icon: 'diagnostics', comingIn: 'v0.4' },
  { path: 'alerts', label: 'Alertas', icon: 'alerts', comingIn: 'v0.2' },
  { path: 'settings', label: 'Configuración', icon: 'settings', shortcut: 7 },
];

/** La sección de un atajo `Ctrl+<n>`, si existe. */
export function sectionForShortcut(key: string): Section | undefined {
  return SECTIONS.find((s) => s.shortcut !== undefined && String(s.shortcut) === key);
}
