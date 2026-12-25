import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Settings } from '../../core/generated/Settings';
import { DEFAULT_SETTINGS, SettingsStore } from '../../core/stores/settings.store';
import { ThemeService } from '../../core/theme/theme.service';
import { SettingsPage, formatSeconds, historySpan } from './settings-page';

describe('SettingsPage', () => {
  let saved: Settings;
  let reject: string | null;
  let size: number | null;

  beforeEach(() => {
    saved = { ...DEFAULT_SETTINGS };
    reject = null;
    size = 27_000_000;
    mockIPC((cmd, payload) => {
      if (cmd === 'get_settings') return saved;
      if (cmd === 'update_settings') {
        if (reject) throw reject;
        saved = (payload as { settings: Settings }).settings;
        return saved;
      }
      if (cmd === 'get_history_size') {
        if (size === null) throw 'acceso denegado';
        return size;
      }
      return null;
    });
  });

  afterEach(() => clearMocks());

  async function setup() {
    await TestBed.inject(SettingsStore).load();
    const fixture = TestBed.createComponent(SettingsPage);
    await fixture.whenStable();
    await new Promise((done) => setTimeout(done)); // la respuesta de `get_history_size`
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
    saved = {
      sampleIntervalMs: 2000,
      theme: 'dark',
      byteUnits: 'decimal',
      networkUnits: 'bytes',
      storeIntervalMs: 15_000,
      rawRetentionHours: 168,
      minuteRetentionDays: 7,
      hourRetentionDays: 90,
    };
    const { input, text } = await setup();
    expect(input('interval-2000').checked).toBe(true);
    expect(input('interval-1000').checked).toBe(false);
    expect(input('theme-dark').checked).toBe(true);
    expect(input('bytes-decimal').checked).toBe(true);
    expect(input('network-bytes').checked).toBe(true);
    expect(input('store-interval-15000').checked).toBe(true);
    expect(input('raw-retention-168').checked).toBe(true);
    expect(input('minute-retention-7').checked).toBe(true);
    expect(input('hour-retention-90').checked).toBe(true);
    expect(text('interval-note')).toContain('10 min de historial');
  });

  it('saves each choice and applies it at once', async () => {
    const { input, pick, text } = await setup();
    await pick('interval-500');
    await pick('theme-light');
    await pick('bytes-decimal');
    await pick('network-bytes');

    expect(saved).toEqual({
      ...DEFAULT_SETTINGS,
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
    const values = [...page.querySelectorAll('input[name="interval"]')].map((el) =>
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
    expect(fieldsets.length).toBe(8);
    expect(fieldsets.every((fieldset) => fieldset.disabled)).toBe(true);
    expect(text('settings-error')).toContain('No se pudieron leer');
  });

  it('shows how much disk the history uses, in the chosen units', async () => {
    saved = { ...DEFAULT_SETTINGS, byteUnits: 'decimal' };
    expect((await setup()).text('history-size')?.replaceAll('\u00a0', ' ')).toBe('27,0 MB');
  });

  it('says why the size is not available', async () => {
    size = null;
    const { page, text } = await setup();
    expect(text('history-size')).toBe('—');
    expect(page.textContent).toContain('acceso denegado');
  });

  it('saves the interval and a longer retention without asking', async () => {
    const { pick, input } = await setup();
    await pick('store-interval-60000');
    await pick('raw-retention-168');
    expect(input('retention-confirm')).toBeNull();
    expect(saved).toEqual({
      ...DEFAULT_SETTINGS,
      storeIntervalMs: 60_000,
      rawRetentionHours: 168,
    });
  });

  it('asks before shortening the retention, and saves only after confirming', async () => {
    const { pick, input, text } = await setup();
    await pick('raw-retention-24');
    expect(text('retention-warning')).toContain('hace más de 24 horas');
    expect(saved.rawRetentionHours).toBe(48);

    await pick('retention-confirm');
    expect(saved.rawRetentionHours).toBe(24);
    expect(input('raw-retention-24').checked).toBe(true);
    expect(input('retention-confirm')).toBeNull();
  });

  it('keeps the retention when the change is cancelled or another setting is picked', async () => {
    const { pick, input } = await setup();
    await pick('minute-retention-7');
    await pick('retention-cancel');
    expect(input('minute-retention-30').checked).toBe(true);
    expect(input('retention-warning')).toBeNull();

    await pick('minute-retention-7');
    await pick('hour-retention-90');
    expect(input('minute-retention-30').checked).toBe(true);
    expect(input('hour-retention-90').checked).toBe(true);
    await pick('theme-dark');
    expect(input('hour-retention-365').checked).toBe(true);
    expect(input('retention-warning')).toBeNull();
    expect(saved).toEqual({ ...DEFAULT_SETTINGS, theme: 'dark' });
  });

  it('describes intervals and how much history they keep', () => {
    expect(formatSeconds(500)).toBe('0,5 s');
    expect(formatSeconds(5000)).toBe('5 s');
    expect(historySpan(500)).toBe('2,5 min');
    expect(historySpan(1000)).toBe('5 min');
    expect(historySpan(5000)).toBe('25 min');
  });
});
