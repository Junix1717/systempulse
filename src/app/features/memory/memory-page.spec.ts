import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Snapshot } from '../../core/generated/Snapshot';
import { SettingsStore } from '../../core/stores/settings.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { testSnapshot } from '../../core/tauri/testing';
import { CHART_INIT } from '../../shared/components/echarts';
import { MemoryPage } from './memory-page';

const GIB = 1024 ** 3;

describe('MemoryPage', () => {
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

  async function setup(recent: Snapshot[]) {
    mockIPC((cmd, payload) => {
      if (cmd === 'subscribe') return 1;
      if (cmd === 'update_settings') return (payload as { settings: unknown }).settings;
      if (cmd === 'set_window_theme') return null;
      return recent;
    });
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(MemoryPage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const plain = (text?: string | null) => text?.replaceAll(' ', ' ').trim();
    const fact = (id: string) => page.querySelector(`[data-testid="fact-${id}"]`);
    return {
      page,
      fixture,
      value: (id: string) => plain(fact(id)?.querySelector('dd')?.textContent),
      reason: (id: string) => fact(id)?.querySelector('.sp-unavailable')?.getAttribute('title'),
      note: (id: string) => plain(fact(id)?.querySelector('.sp-caption')?.textContent),
    };
  }

  function sample(pagefile: [number, number] | null): Snapshot {
    const snapshot = testSnapshot(10, 1000);
    snapshot.memory = {
      totalBytes: 16 * GIB,
      availableBytes: 12 * GIB,
      usedBytes: 4 * GIB,
      commitUsedBytes: 6 * GIB,
      commitLimitBytes: 24 * GIB,
      pagefileUsedBytes: pagefile?.[0] ?? null,
      pagefileTotalBytes: pagefile?.[1] ?? null,
    };
    return snapshot;
  }

  it('shows physical memory, commit and the page file', async () => {
    const { value, note, page } = await setup([sample([GIB / 2, 8 * GIB])]);
    expect(value('used')).toBe('4,0 GB');
    expect(note('used')).toBe('25,0 % del total');
    expect(value('available')).toBe('12,0 GB');
    expect(value('total')).toBe('16,0 GB');
    expect(value('commit')).toBe('6,0 GB de 24,0 GB');
    expect(note('commit')).toContain('25,0 % del límite');
    expect(value('pagefile')).toBe('512,0 MB de 8,0 GB');
    expect(page.querySelector('[data-testid="memory-note"]')?.textContent).toContain(
      'lista modificada',
    );
  });

  it('explains a page file that could not be read, and tells apart having none', async () => {
    const missing = await setup([sample(null)]);
    expect(missing.value('pagefile')).toContain('—');
    expect(missing.reason('pagefile')).toContain('archivo de paginación');
  });

  it('says so when there is no page file', async () => {
    const { value } = await setup([sample([0, 0])]);
    expect(value('pagefile')).toBe('Sin archivo de paginación');
  });

  it('switches to decimal units as soon as they are chosen', async () => {
    const { value, fixture } = await setup([sample([GIB / 2, 8 * GIB])]);
    await TestBed.inject(SettingsStore).update({ byteUnits: 'decimal' });
    await fixture.whenStable();
    expect(value('total')).toBe('17,2 GB');
    expect(value('pagefile')).toBe('536,9 MB de 8,6 GB');
  });

  it('waits for the first sample', async () => {
    const { value, reason } = await setup([]);
    expect(value('used')).toContain('—');
    expect(reason('used')).toBe('Esperando la primera muestra');
  });
});
