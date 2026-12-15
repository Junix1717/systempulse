import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { DiskMetrics } from '../../core/generated/DiskMetrics';
import type { NetworkMetrics } from '../../core/generated/NetworkMetrics';
import type { Snapshot } from '../../core/generated/Snapshot';
import { StaticInfoStore } from '../../core/stores/static-info.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { TEST_STATIC_INFO, testSnapshot } from '../../core/tauri/testing';
import { OverviewPage } from './overview-page';

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

const disk = (id: string, readBps: number | null, writeBps: number | null): DiskMetrics => ({
  id,
  mountPoint: `${id}\\`,
  label: '',
  fileSystem: 'NTFS',
  kind: 'ssd',
  totalBytes: null,
  availableBytes: null,
  readBps,
  writeBps,
});

const network = (id: string, rxBps: number | null, txBps: number | null): NetworkMetrics => ({
  id,
  name: id,
  adapter: '',
  rxBps,
  txBps,
  rxTotalBytes: 0,
  txTotalBytes: 0,
});

describe('OverviewPage', () => {
  afterEach(() => clearMocks());

  /** Monta la página con los stores ya arrancados (en la app lo hace el shell). */
  async function setup(recent: Snapshot[], staticInfo: unknown = TEST_STATIC_INFO) {
    mockIPC((cmd) => {
      if (cmd === 'get_static_info') {
        if (staticInfo instanceof Error) throw staticInfo;
        return staticInfo;
      }
      return cmd === 'subscribe' ? 1 : recent;
    });
    await TestBed.inject(StaticInfoStore).load();
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(OverviewPage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const card = (resource: string) =>
      page.querySelector<HTMLElement>(`[data-testid="card-${resource}"]`)!;
    const plain = (text?: string | null) => text?.replaceAll('\u00a0', ' ').trim();
    return {
      page,
      card,
      value: (resource: string) => plain(card(resource).querySelector('.sp-value')?.textContent),
      secondary: (resource: string) =>
        plain(card(resource).querySelector('.card__secondary')?.textContent),
      reason: (resource: string) =>
        card(resource).querySelector('.sp-value .sp-unavailable')?.getAttribute('title'),
      facts: plain(page.querySelector('dl')?.textContent) ?? '',
    };
  }

  function fullSnapshot(tsMs: number): Snapshot {
    const snapshot = testSnapshot(23.44, tsMs);
    snapshot.cpu.nominalFreqMhz = 2611;
    snapshot.memory.totalBytes = 16 * GIB;
    snapshot.memory.usedBytes = 4 * GIB;
    snapshot.disks = [disk('C:', 2 * MIB, MIB), disk('E:', MIB, null)];
    snapshot.networks = [network('wifi', 1_000_000, 250_000), network('eth', 0, 0)];
    return snapshot;
  }

  it('shows the four resources with their totals and history', async () => {
    const { card, value, secondary } = await setup([fullSnapshot(1000), fullSnapshot(2000)]);
    expect(value('cpu')).toBe('23,4 %');
    expect(secondary('cpu')).toBe('Velocidad: 2,61 GHz');
    expect(value('memory')).toBe('25,0 %');
    expect(secondary('memory')).toBe('4,0 GB de 16,0 GB');
    expect(value('disk')).toBe('4,0 MB/s');
    expect(secondary('disk')).toBe('Lectura: 3,0 MB/s · Escritura: 1,0 MB/s');
    expect(value('network')).toBe('10,0 Mbps');
    expect(secondary('network')).toBe('Bajada: 8,0 Mbps · Subida: 2,0 Mbps');
    for (const resource of ['cpu', 'memory', 'disk', 'network']) {
      expect(card(resource).querySelectorAll('polyline').length).toBe(1);
    }
  });

  it('shows the machine with its uptime, and why there is no temperature', async () => {
    const { page, facts } = await setup([testSnapshot(10, 3_600_000)]);
    expect(facts).toContain('CPU de prueba');
    expect(facts).toContain('2 físicos · 4 lógicos');
    expect(facts).toContain('equipo-de-prueba');
    expect(facts).toContain('0:01:00:00');
    expect(page.querySelector('dl [title="No disponible sin driver"]')).not.toBeNull();
  });

  it('never shows a missing value as zero, and explains it', async () => {
    const snapshot = testSnapshot(null, 1000);
    snapshot.disks = [disk('C:', null, null)];
    const { value, reason } = await setup([snapshot]);
    for (const resource of ['cpu', 'memory', 'disk', 'network']) {
      expect(value(resource)).toContain('—');
      expect(value(resource)).not.toContain('0');
    }
    expect(reason('disk')).toContain('dos lecturas');
    expect(reason('network')).toBe('Sin red activa');
  });

  it('waits for the first sample', async () => {
    const { reason } = await setup([]);
    expect(reason('cpu')).toBe('Esperando la primera muestra');
  });

  it('shows why the backend is not available', async () => {
    const { page } = await setup([], new Error('backend caído'));
    expect(page.textContent).toContain('backend caído');
  });
});
