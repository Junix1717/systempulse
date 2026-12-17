import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { NetworkMetrics } from '../../core/generated/NetworkMetrics';
import type { Snapshot } from '../../core/generated/Snapshot';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { testSnapshot } from '../../core/tauri/testing';
import { CHART_INIT } from '../../shared/components/echarts';
import { NetworkPage } from './network-page';

const GIB = 1024 ** 3;

const network = (id: string, overrides: Partial<NetworkMetrics> = {}): NetworkMetrics => ({
  id,
  name: id,
  adapter: `Adaptador ${id}`,
  rxBps: 1_000_000,
  txBps: 250_000,
  rxTotalBytes: 3 * GIB,
  txTotalBytes: GIB / 2,
  ...overrides,
});

function sample(networks: NetworkMetrics[]): Snapshot {
  const snapshot = testSnapshot(10, 1000);
  snapshot.networks = networks;
  return snapshot;
}

const plain = (text?: string | null) => text?.replaceAll('\u00a0', ' ').replace(/\s+/g, ' ').trim();

describe('NetworkPage', () => {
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
    mockIPC((cmd) => (cmd === 'subscribe' ? 1 : recent));
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(NetworkPage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    const card = (id: string) => page.querySelector<HTMLElement>(`[data-testid="interface-${id}"]`);
    const field = (id: string, name: string) =>
      plain(card(id)?.querySelector(`[data-field="${name}"]`)?.textContent);
    return { fixture, page, card, field };
  }

  it('shows each interface in bits per second, with its totals', async () => {
    const { field, card, page } = await setup([sample([network('wifi', { name: 'Wi-Fi' })])]);
    expect(field('wifi', 'name')).toBe('Wi-Fi');
    expect(field('wifi', 'adapter')).toBe('Adaptador wifi');
    expect(field('wifi', 'rx')).toBe('8,0 Mbps');
    expect(field('wifi', 'tx')).toBe('2,0 Mbps');
    expect(field('wifi', 'received')).toBe('3,0 GB');
    expect(field('wifi', 'sent')).toBe('512,0 MB');
    expect(card('wifi')?.getAttribute('aria-pressed')).toBe('true');
    expect(page.textContent).toContain('Tráfico de Wi-Fi');
    // Con una sola interfaz, el total sería repetir lo mismo.
    expect(page.querySelector('[data-testid="network-totals"]')).toBeNull();
  });

  it('adds up every interface and charts the one that is chosen', async () => {
    const { fixture, card, page } = await setup([
      sample([network('wifi'), network('eth', { rxBps: 0, txBps: null })]),
    ]);
    expect(plain(page.querySelector('[data-testid="network-totals"]')?.textContent)).toBe(
      'Todas las interfaces: bajada 8,0 Mbps · subida 2,0 Mbps',
    );
    card('eth')!.click();
    await fixture.whenStable();
    expect(card('eth')?.getAttribute('aria-pressed')).toBe('true');
    expect(page.textContent).toContain('Tráfico de eth');
  });

  it('never shows an unknown rate as zero', async () => {
    const { field } = await setup([sample([network('wifi', { rxBps: null, txBps: null })])]);
    expect(field('wifi', 'rx')).toBe('—');
    expect(field('wifi', 'tx')).toBe('—');
  });

  it('says so when no interface is active', async () => {
    const { page } = await setup([sample([])]);
    expect(page.querySelector('[data-testid="network-empty"]')?.textContent).toContain(
      'Sin red activa',
    );
    expect(page.querySelector('sp-chart')).toBeNull();
  });
});
