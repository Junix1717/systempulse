import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Snapshot } from '../../core/generated/Snapshot';
import { StaticInfoStore } from '../../core/stores/static-info.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { TEST_STATIC_INFO, testSnapshot } from '../../core/tauri/testing';
import { CHART_INIT } from '../../shared/components/echarts';
import { CpuPage, baseByKind } from './cpu-page';

interface Option {
  xAxis: { min: number; max: number };
  series: { data: unknown[] }[];
}

describe('CpuPage', () => {
  const instance = { setOption: vi.fn(), resize: vi.fn(), dispose: vi.fn() };

  beforeEach(() => {
    vi.clearAllMocks();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    TestBed.configureTestingModule({
      providers: [{ provide: CHART_INIT, useValue: () => instance }],
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    clearMocks();
  });

  /** Monta la página con los stores ya arrancados (en la app lo hace el shell). */
  async function setup(recent: Snapshot[]) {
    mockIPC((cmd) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      return cmd === 'subscribe' ? 1 : recent;
    });
    await TestBed.inject(StaticInfoStore).load();
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(CpuPage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const plain = (text?: string | null) => text?.replaceAll(' ', ' ').trim();
    const fact = (id: string) => page.querySelector(`[data-testid="fact-${id}"]`);
    return {
      fixture,
      page,
      value: (id: string) => plain(fact(id)?.querySelector('dd')?.textContent),
      reason: (id: string) => fact(id)?.querySelector('.sp-unavailable')?.getAttribute('title'),
      note: (id: string) => plain(fact(id)?.querySelector('.sp-caption')?.textContent),
      option: () => instance.setOption.mock.lastCall?.[0] as Option,
    };
  }

  function sample(tsMs: number, totalPct: number | null = 23.44): Snapshot {
    const snapshot = testSnapshot(totalPct, tsMs);
    snapshot.cpu.perCorePct = [10, 20, 30, 40];
    snapshot.cpu.nominalFreqMhz = 1690;
    snapshot.cpu.effectiveFreqMhz = 2611;
    return snapshot;
  }

  it('shows usage, both speeds, cores and the base speed of each kind of core', async () => {
    const { value, note, page } = await setup([sample(1000)]);
    expect(page.querySelector('[data-testid="cpu-model"]')?.textContent).toContain('CPU de prueba');
    expect(value('usage')).toBe('23,4 %');
    expect(value('speed')).toBe('1,69 GHz');
    expect(value('effective')).toBe('2,61 GHz');
    expect(note('effective')).toContain('Estimación');
    expect(value('cores')).toBe('2 físicos · 4 lógicos');
    expect(value('base')).toBe('P: 2,00 GHz · E: 1,50 GHz');
    expect(page.querySelectorAll('.cores__cell').length).toBe(4);
    expect(page.querySelector('.cores__cell')?.textContent?.replaceAll('\u00a0', ' ')).toContain(
      '10 %',
    );
  });

  it('never shows a missing value as zero, and explains it', async () => {
    const snapshot = sample(1000, null);
    snapshot.cpu.nominalFreqMhz = null;
    snapshot.cpu.effectiveFreqMhz = null;
    snapshot.cpu.perCorePct = [];
    const { value, reason, page } = await setup([snapshot]);
    for (const id of ['usage', 'speed', 'effective']) {
      expect(value(id)).toContain('—');
      expect(value(id)).not.toContain('0');
      expect(reason(id)).toBe('Windows no dio un valor válido');
    }
    expect(reason('temperature')).toBe('No disponible sin driver');
    // Sin uso por núcleo, la cuadrícula sigue ahí, con huecos, y se explica.
    expect(page.querySelector('[data-testid="cpu-cores-missing"]')).not.toBeNull();
    expect(page.querySelectorAll('.cores__cell--empty').length).toBe(4);
  });

  it('marks the samples that came from the fallback source', async () => {
    const fallback = sample(2000, 50);
    fallback.cpu.totalSource = 'systemTimes';
    const { page, option } = await setup([sample(1000), fallback, sample(3000)]);
    expect(page.querySelector('[data-testid="cpu-fallback"]')?.textContent).toContain(
      '1 muestra con círculo',
    );
    const data = option().series[0].data;
    expect(data[0]).toEqual([1000, 23.44]);
    expect(data[1]).toMatchObject({ value: [2000, 50], symbol: 'emptyCircle' });
  });

  it('says nothing about the fallback when every sample came from PDH', async () => {
    const { page } = await setup([sample(1000), sample(2000)]);
    expect(page.querySelector('[data-testid="cpu-fallback"]')).toBeNull();
  });

  it('switches the chart between 60 s and 5 min', async () => {
    const { fixture, page, option } = await setup([sample(0), sample(400_000)]);
    expect(option().xAxis.min).toBe(340_000);
    const fiveMinutes = page.querySelector<HTMLButtonElement>('[data-window="300000"]')!;
    fiveMinutes.click();
    await fixture.whenStable();
    expect(fiveMinutes.getAttribute('aria-pressed')).toBe('true');
    expect(option().xAxis.min).toBe(100_000);
  });

  it('waits for the first sample', async () => {
    const { reason } = await setup([]);
    expect(reason('usage')).toBe('Esperando la primera muestra');
  });
});

describe('baseByKind', () => {
  const plain = (text: string | null) => text?.replaceAll('\u00a0', ' ');

  it('labels P and E only on a hybrid CPU', () => {
    expect(plain(baseByKind([1700, 1700, 1200, 1200], 4))).toBe('P: 1,70 GHz · E: 1,20 GHz');
    expect(plain(baseByKind([2400, 2400], 2))).toBe('2,40 GHz');
  });

  it('gives up when the list does not match the processors', () => {
    expect(baseByKind([], 4)).toBeNull();
    expect(baseByKind([1700, 1200], 4)).toBeNull();
  });
});
