import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Settings } from '../../core/generated/Settings';
import { DEFAULT_SETTINGS, SettingsStore } from '../../core/stores/settings.store';
import { ThemeService } from '../../core/theme/theme.service';
import { SettingsPage, formatSeconds, historySpan } from './settings-page';

describe('SettingsPage', () => {
  let saved: Settings;
  let reject: string | null;

  beforeEach(() => {
    saved = { ...DEFAULT_SETTINGS };
    reject = null;
    mockIPC((cmd, payload) => {
      if (cmd === 'get_settings') return saved;
      if (cmd === 'update_settings') {
        if (reject) throw reject;
        saved = (payload as { settings: Settings }).settings;
        return saved;
      }
      return null;
    });
  });

  afterEach(() => clearMocks());

  async function setup() {
    await TestBed.inject(SettingsStore).load();
    const fixture = TestBed.createComponent(SettingsPage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const input = (id: string) =>
      page.querySelector<HTMLInputElement>(`[data-testid="${id}"]`) as HTMLInputElement;
    const pick = async (id: string) => {
      input(id).click();
      await TestBed.inject(SettingsStore).update({});
      await fixture.whenStable();
    };
    const text = (id: string) => page.querySelector(`[data-testid="${id}"]`)?.textContent?.trim();
    return { page, input, pick, text };
  }

  it('marks the saved choices', async () => {
    saved = { sampleIntervalMs: 2000, theme: 'dark', byteUnits: 'decimal', networkUnits: 'bytes' };
    const { input, text } = await setup();
    expect(input('interval-2000').checked).toBe(true);
    expect(input('interval-1000').checked).toBe(false);
    expect(input('theme-dark').checked).toBe(true);
    expect(input('bytes-decimal').checked).toBe(true);
    expect(input('network-bytes').checked).toBe(true);
    expect(text('interval-note')).toContain('10 min de historial');
  });

  it('saves each choice and applies it at once', async () => {
    const { input, pick, text } = await setup();
    await pick('interval-500');
    await pick('theme-light');
    await pick('bytes-decimal');
    await pick('network-bytes');

    expect(saved).toEqual({
      sampleIntervalMs: 500,
      theme: 'light',
      byteUnits: 'decimal',
      networkUnits: 'bytes',
    });
    expect(input('interval-500').checked).toBe(true);
    expect(TestBed.inject(ThemeService).mode()).toBe('light');
    expect(text('settings-status')).toContain('sin reiniciar');
  });

  it('keeps the saved choice marked and explains a rejected change', async () => {
    const { input, pick, text } = await setup();
    reject = 'no se pudo guardar settings.json: acceso denegado';
    await pick('interval-5000');

    expect(saved.sampleIntervalMs).toBe(1000);
    expect(input('interval-1000').checked).toBe(true);
    expect(input('interval-5000').checked).toBe(false);
    expect(text('settings-error')).toContain('acceso denegado');
  });

  it('offers an interval from the file that is not in the list', async () => {
    saved = { ...DEFAULT_SETTINGS, sampleIntervalMs: 1500 };
    const { input, page } = await setup();
    expect(input('interval-1500').checked).toBe(true);
    const values = [...page.querySelectorAll('[name="interval"]')].map((el) =>
      el.getAttribute('data-testid'),
    );
    expect(values).toEqual([
      'interval-500',
      'interval-1000',
      'interval-1500',
      'interval-2000',
      'interval-5000',
    ]);
  });

  it('disables the choices until the settings are loaded', async () => {
    mockIPC(() => Promise.reject('sin backend'));
    const { page, text } = await setup();
    const fieldsets = [...page.querySelectorAll('fieldset')];
    expect(fieldsets.length).toBe(4);
    expect(fieldsets.every((fieldset) => fieldset.disabled)).toBe(true);
    expect(text('settings-error')).toContain('No se pudieron leer');
  });

  it('describes intervals and how much history they keep', () => {
    expect(formatSeconds(500)).toBe('0,5 s');
    expect(formatSeconds(5000)).toBe('5 s');
    expect(historySpan(500)).toBe('2,5 min');
    expect(historySpan(1000)).toBe('5 min');
    expect(historySpan(5000)).toBe('25 min');
  });
});
