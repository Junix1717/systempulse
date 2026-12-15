import { DOCUMENT } from '@angular/common';
import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { ThemeService } from './theme.service';

/** `matchMedia` falso: permite simular que Windows cambia de tema. */
function fakeMatchMedia(initiallyDark: boolean) {
  const listeners = new Set<(event: MediaQueryListEvent) => void>();
  const media = {
    matches: initiallyDark,
    addEventListener: (_: string, fn: (event: MediaQueryListEvent) => void) => listeners.add(fn),
    removeEventListener: (_: string, fn: (event: MediaQueryListEvent) => void) =>
      listeners.delete(fn),
  };
  const setDark = (dark: boolean) => {
    media.matches = dark;
    listeners.forEach((fn) => fn({ matches: dark } as MediaQueryListEvent));
  };
  return { matchMedia: () => media as unknown as MediaQueryList, setDark };
}

describe('ThemeService', () => {
  let calls: unknown[];

  function setup(initiallyDark: boolean) {
    const fake = fakeMatchMedia(initiallyDark);
    const doc = document.implementation.createHTMLDocument();
    Object.defineProperty(doc, 'defaultView', {
      value: { matchMedia: fake.matchMedia },
    });
    TestBed.configureTestingModule({ providers: [{ provide: DOCUMENT, useValue: doc }] });
    const service = TestBed.inject(ThemeService);
    TestBed.tick();
    return { service, doc, setDark: fake.setDark };
  }

  beforeEach(() => {
    calls = [];
    // Simula que la app corre dentro de Tauri: `isTauri()` lee esta marca global.
    (globalThis as { isTauri?: boolean }).isTauri = true;
    mockIPC((cmd, payload) => {
      if (cmd === 'set_window_theme') calls.push((payload as { theme: string }).theme);
      return null;
    });
  });

  afterEach(() => {
    clearMocks();
    delete (globalThis as { isTauri?: boolean }).isTauri;
  });

  it('follows Windows in system mode, also when Windows changes', () => {
    const { service, doc, setDark } = setup(true);
    expect(service.resolved()).toBe('dark');
    expect(doc.documentElement.dataset['theme']).toBe('dark');

    setDark(false);
    TestBed.tick();
    expect(service.resolved()).toBe('light');
    expect(doc.documentElement.dataset['theme']).toBe('light');
  });

  it('a fixed mode ignores Windows', () => {
    const { service, doc, setDark } = setup(false);
    service.mode.set('dark');
    TestBed.tick();
    expect(doc.documentElement.dataset['theme']).toBe('dark');

    setDark(false);
    TestBed.tick();
    expect(service.resolved()).toBe('dark');
  });

  it('syncs the native title bar with the chosen mode', async () => {
    const { service } = setup(false);
    service.mode.set('light');
    TestBed.tick();
    await new Promise((resolve) => setTimeout(resolve));
    expect(calls).toEqual(['system', 'light']);
  });
});
