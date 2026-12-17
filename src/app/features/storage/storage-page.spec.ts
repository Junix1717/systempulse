import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { DiskMetrics } from '../../core/generated/DiskMetrics';
import type { Snapshot } from '../../core/generated/Snapshot';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { testSnapshot } from '../../core/tauri/testing';
import { CHART_INIT } from '../../shared/components/echarts';
import { StoragePage, describeVolume } from './storage-page';

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

const disk = (id: string, overrides: Partial<DiskMetrics> = {}): DiskMetrics => ({
  id,
  mountPoint: `${id}\\`,
  label: '',
  fileSystem: 'NTFS',
  kind: 'ssd',
  totalBytes: 100 * GIB,
  availableBytes: 40 * GIB,
  readBps: 2 * MIB,
  writeBps: MIB,
  ...overrides,
});

function sample(tsMs: number, disks: DiskMetrics[]): Snapshot {
  const snapshot = testSnapshot(10, tsMs);
  snapshot.disks = disks;
  return snapshot;
}

const plain = (text?: string | null) => text?.replaceAll('\u00a0', ' ').replace(/\s+/g, ' ').trim();

describe('StoragePage', () => {
  const instance = { setOption: vi.fn(), resize: vi.fn(), dispose: vi.fn() };
  let channel: Channel<Snapshot>;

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
      if (cmd === 'subscribe') {
        channel = (payload as { onSnapshot: Channel<Snapshot> }).onSnapshot;
        return 1;
      }
      return recent;
    });
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(StoragePage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const volume = (id: string) => page.querySelector<HTMLElement>(`[data-testid="volume-${id}"]`);
    const field = (id: string, name: string) =>
      plain(volume(id)?.querySelector(`[data-field="${name}"]`)?.textContent);
    const send = async (snapshot: Snapshot) => {
      channel.onmessage(snapshot);
      await fixture.whenStable();
    };
    return { page, volume, field, send };
  }

  const chartNames = () =>
    (instance.setOption.mock.lastCall?.[0] as { series: { name: string }[] }).series.map(
      (s) => s.name,
    );

  it('lists each volume with its capacity and activity', async () => {
    const { volume, field } = await setup([
      sample(1000, [disk('C:', { label: 'Windows' }), disk('E:', { kind: 'removable' })]),
    ]);
    expect(plain(volume('C:')?.querySelector('.device__name')?.textContent)).toBe('C: Windows');
    expect(plain(volume('C:')?.textContent)).toContain('SSD · NTFS');
    expect(plain(volume('E:')?.textContent)).toContain('Extraíble');
    expect(field('C:', 'capacity')).toBe('40,0 GB libres de 100,0 GB (60 % ocupado)');
    expect(field('C:', 'read')).toBe('2,0 MB/s');
    expect(field('C:', 'write')).toBe('1,0 MB/s');
    expect(volume('C:')?.getAttribute('aria-pressed')).toBe('true');
    expect(chartNames()).toEqual(['Lectura', 'Escritura']);
  });

  it('shows a pen drive when it appears and selects another volume when it goes', async () => {
    const { volume, send } = await setup([sample(1000, [disk('C:')])]);
    expect(volume('E:')).toBeNull();

    await send(sample(2000, [disk('C:'), disk('E:', { kind: 'removable', readBps: null })]));
    volume('E:')!.click();
    await send(sample(3000, [disk('C:'), disk('E:', { kind: 'removable' })]));
    expect(volume('E:')?.getAttribute('aria-pressed')).toBe('true');

    await send(sample(4000, [disk('C:')]));
    expect(volume('E:')).toBeNull();
    expect(volume('C:')?.getAttribute('aria-pressed')).toBe('true');
  });

  it('never shows an unknown capacity or rate as zero', async () => {
    const { volume, field } = await setup([
      sample(1000, [disk('C:', { totalBytes: null, readBps: null, writeBps: null })]),
    ]);
    expect(field('C:', 'capacity')).toContain('—');
    expect(volume('C:')?.querySelector('.capacity')).toBeNull();
    expect(field('C:', 'read')).toBe('—');
    expect(field('C:', 'write')).toBe('—');
  });

  it('says why there is nothing to show', async () => {
    const waiting = await setup([]);
    expect(waiting.page.querySelector('[data-testid="storage-empty"]')?.textContent).toContain(
      'Esperando',
    );
    expect(waiting.page.querySelector('sp-chart')).toBeNull();
  });

  it('warns when a volume is almost full', async () => {
    const { volume } = await setup([
      sample(1000, [disk('C:', { availableBytes: 5 * GIB }), disk('D:')]),
    ]);
    expect(describeVolume(disk('C:', { availableBytes: 5 * GIB })).usedPct).toBe(95);
    expect(volume('C:')?.querySelector('.capacity__used--full')).not.toBeNull();
    expect(volume('D:')?.querySelector('.capacity__used--full')).toBeNull();
  });
});
