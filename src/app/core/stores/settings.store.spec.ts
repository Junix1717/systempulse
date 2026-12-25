import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Settings } from '../generated/Settings';
import { ThemeService } from '../theme/theme.service';
import { DEFAULT_SETTINGS, SettingsStore } from './settings.store';

/** Backend simulado solo para estas pruebas: guarda lo que recibe. */
class FakeSettingsBackend {
  saved: Settings = { ...DEFAULT_SETTINGS, sampleIntervalMs: 2000, theme: 'dark' };
  readonly updates: Settings[] = [];
  failNext: string | null = null;
  gate: Promise<void> = Promise.resolve();

  install(): void {
    mockIPC(async (cmd, payload) => {
      if (cmd === 'get_settings') return this.saved;
      if (cmd === 'update_settings') {
        const { settings } = payload as { settings: Settings };
        this.updates.push(settings);
        await this.gate;
        if (this.failNext) {
          const message = this.failNext;
          this.failNext = null;
          throw message;
        }
        this.saved = settings;
        return settings;
      }
      if (cmd === 'set_window_theme') return null;
      throw new Error(`comando inesperado: ${cmd}`);
    });
  }
}

describe('SettingsStore', () => {
  let backend: FakeSettingsBackend;

  beforeEach(() => {
    backend = new FakeSettingsBackend();
    backend.install();
  });

  afterEach(() => clearMocks());

  it('uses the defaults until the saved settings arrive, then applies them', async () => {
    const store = TestBed.inject(SettingsStore);
    expect(store.settings()).toEqual(DEFAULT_SETTINGS);
    expect(store.loaded()).toBe(false);

    await Promise.all([store.load(), store.load()]);
    expect(store.loaded()).toBe(true);
    expect(store.intervalMs()).toBe(2000);
    TestBed.tick();
    expect(TestBed.inject(ThemeService).mode()).toBe('dark');
  });

  it('saves a change on top of the current settings and applies the units', async () => {
    const store = TestBed.inject(SettingsStore);
    await store.load();
    const format = store.format();

    expect(await store.update({ byteUnits: 'decimal', networkUnits: 'bytes' })).toBe(true);
    expect(backend.updates).toEqual([
      {
        ...DEFAULT_SETTINGS,
        sampleIntervalMs: 2000,
        theme: 'dark',
        byteUnits: 'decimal',
        networkUnits: 'bytes',
      },
    ]);
    expect(store.units()).toEqual({ bytes: 'decimal', network: 'bytes' });
    expect(store.format()).not.toBe(format);
    expect(store.format().bytes(1_000_000_000)?.replaceAll('\u00a0', ' ')).toBe('1,0 GB');
    expect(store.format().network(1_000_000)?.replaceAll('\u00a0', ' ')).toBe('1,0 MB/s');
  });

  it('keeps the settings and explains why when saving fails', async () => {
    const store = TestBed.inject(SettingsStore);
    await store.load();
    backend.failNext = 'el intervalo de 400 ms está fuera del rango permitido (500–5000 ms)';

    expect(await store.update({ sampleIntervalMs: 400 })).toBe(false);
    expect(store.intervalMs()).toBe(2000);
    expect(store.error()).toContain('fuera del rango');

    expect(await store.update({ sampleIntervalMs: 1000 })).toBe(true);
    expect(store.error()).toBeNull();
  });

  it('saves one change at a time, each on top of the previous one', async () => {
    const store = TestBed.inject(SettingsStore);
    await store.load();
    let open!: () => void;
    backend.gate = new Promise((resolve) => (open = resolve));

    const first = store.update({ theme: 'light' });
    const second = store.update({ sampleIntervalMs: 5000 });
    await Promise.resolve();
    expect(store.saving()).toBe(true);
    open();
    await Promise.all([first, second]);

    expect(backend.updates.map((s) => [s.theme, s.sampleIntervalMs])).toEqual([
      ['light', 2000],
      ['light', 5000],
    ]);
    expect(store.saving()).toBe(false);
  });

  it('keeps the defaults and says so if the settings cannot be read', async () => {
    mockIPC(() => Promise.reject('sin backend'));
    const store = TestBed.inject(SettingsStore);
    await store.load();
    expect(store.loaded()).toBe(false);
    expect(store.settings()).toEqual(DEFAULT_SETTINGS);
    expect(store.error()).toContain('No se pudieron leer los ajustes');
  });
});
