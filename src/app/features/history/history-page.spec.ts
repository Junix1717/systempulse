import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { History } from '../../core/generated/History';
import type { HistorySeries } from '../../core/generated/HistorySeries';
import type { Snapshot } from '../../core/generated/Snapshot';
import type { StoreStatus } from '../../core/generated/StoreStatus';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { testSnapshot } from '../../core/tauri/testing';
import { CHART_INIT } from '../../shared/components/echarts';
import { HistoryPage, describeStatus } from './history-page';

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

const STATUS: StoreStatus = {
  state: { kind: 'recording' },
  savedWindows: 1,
  conflicts: 0,
  lostWindows: 0,
  lostSamples: 0,
  corruptCopy: null,
};

const series = (avg: (number | null)[], stats: Partial<HistorySeries['stats']> = {}) => ({
  avg,
  max: avg,
  stats: { avg: null, max: null, p95: null, ...stats },
});

function sampleHistory(overrides: Partial<History> = {}): History {
  return {
    range: 'hour',
    startMs: 1000,
    stepMs: 5000,
    statsLevel: 'raw',
    cpu: series([10, null, 30], { avg: 20, max: 95.5, p95: 60 }),
    memory: series([GIB, GIB, GIB], { avg: GIB, max: 2 * GIB, p95: GIB }),
    memoryTotalBytes: 16 * GIB,
    diskRead: series([0, 0, 0], { avg: MIB, max: 4 * MIB, p95: 2 * MIB }),
    diskWrite: series([null, null, null]),
    networkRx: series([1, 1, 1], { avg: 1_000_000, max: 2_000_000, p95: 1_500_000 }),
    networkTx: series([1, 1, 1], { avg: 0, max: 0, p95: 0 }),
    disks: [{ id: 7, mountPoint: 'C:', label: 'Windows' }],
    networks: [{ id: 9, name: 'Wi-Fi' }],
    ...overrides,
  };
}

const plain = (text?: string | null) => text?.replaceAll('\u00a0', ' ').replace(/\s+/g, ' ').trim();

describe('HistoryPage', () => {
  const instance = {
    setOption: vi.fn(),
    resize: vi.fn(),
    dispose: vi.fn(),
    on: vi.fn(),
    dispatchAction: vi.fn(),
  };
  let requests: { range: string; disk: number | null; network: number | null }[];
  let respond: (range: string, disk: number | null) => History | Promise<History>;
  let status: StoreStatus;
  let live: { onmessage(snapshot: Snapshot): void };

  beforeEach(() => {
    vi.clearAllMocks();
    requests = [];
    respond = (range) => sampleHistory({ range: range as History['range'] });
    status = STATUS;
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    mockIPC((cmd, payload) => {
      if (cmd === 'get_history') {
        const args = payload as (typeof requests)[number];
        requests.push(args);
        return respond(args.range, args.disk);
      }
      if (cmd === 'get_history_status') return status;
      if (cmd === 'subscribe') {
        live = (payload as { onSnapshot: typeof live }).onSnapshot;
        return 1;
      }
      return [testSnapshot(1, 60_000)];
    });
    TestBed.configureTestingModule({
      providers: [{ provide: CHART_INIT, useValue: () => instance }],
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    clearMocks();
  });

  async function setup() {
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(HistoryPage);
    const page = fixture.nativeElement as HTMLElement;
    const find = <T extends HTMLElement>(id: string) =>
      page.querySelector<T>(`[data-testid="${id}"]`);
    const settle = async () => {
      // Las respuestas de `mockIPC` llegan en otra vuelta del bucle de eventos.
      await new Promise((resolve) => setTimeout(resolve));
      await fixture.whenStable();
    };
    await settle();
    const pick = async (range: number) => {
      page.querySelector<HTMLButtonElement>(`[data-window="${range}"]`)?.click();
      await settle();
    };
    return { fixture, page, find, settle, pick };
  }

  const cells = (row: HTMLElement | null) =>
    [...(row?.querySelectorAll('td') ?? [])].map((cell) => plain(cell.textContent));

  it('shows the statistics of each metric in the chosen units', async () => {
    const { page, find } = await setup();
    expect(page.querySelectorAll('sp-chart').length).toBe(4);
    expect(cells(find('stats-cpu'))).toEqual(['20,0 %', '95,5 %', '60,0 %']);
    expect(cells(find('stats-memory'))).toEqual(['1,0 GB', '2,0 GB', '1,0 GB']);
    expect(cells(find('stats-disk-read'))).toEqual(['1,0 MB/s', '4,0 MB/s', '2,0 MB/s']);
    expect(cells(find('stats-network-rx'))).toEqual(['8,0 Mbps', '16,0 Mbps', '12,0 Mbps']);
    expect(cells(find('stats-disk-write'))[0]).toContain('Sin datos en este tramo');
    expect(find('history-note')?.textContent).toContain('cada 5 segundos');
    expect(find('history-notice')).toBeNull();
  });

  it('draws mean and maximum, with the gaps as gaps', async () => {
    await setup();
    const cpu = instance.setOption.mock.calls
      .map(([option]) => option as { series: { name: string; data: unknown[] }[] })
      .find(({ series }) => series[0]?.name === 'Uso');
    expect(cpu?.series.map((s) => s.name)).toEqual(['Uso', 'Uso (máx.)']);
    expect(cpu?.series[0].data).toEqual([
      [1000, 10],
      [6000, null],
      [11_000, 30],
    ]);
  });

  it('asks again when the range or the device changes', async () => {
    const { find, settle, pick } = await setup();
    requests.length = 0;
    await pick(7 * 24 * 3_600_000);
    expect(requests).toEqual([{ range: 'week', disk: null, network: null }]);

    const select = find<HTMLSelectElement>('history-select-disk');
    expect([...(select?.options ?? [])].map((o) => plain(o.textContent))).toEqual([
      'Todas las unidades',
      'C: (Windows)',
    ]);
    if (select) select.value = '7';
    select?.dispatchEvent(new Event('change'));
    await settle();
    expect(requests.at(-1)).toEqual({ range: 'week', disk: 7, network: null });
    expect(find<HTMLSelectElement>('history-select-disk')?.value).toBe('7');

    // En el tramo nuevo esa unidad no tiene datos: se vuelve al total.
    respond = () => sampleHistory({ disks: [] });
    await pick(3_600_000);
    await settle();
    expect(requests.at(-1)).toEqual({ range: 'hour', disk: null, network: null });
  });

  it('refreshes once a minute, with the live snapshots', async () => {
    const { settle } = await setup();
    requests.length = 0;
    live.onmessage(testSnapshot(1, 61_000));
    live.onmessage(testSnapshot(1, 119_000));
    await settle();
    expect(requests.length).toBe(0);
    live.onmessage(testSnapshot(1, 120_000));
    await settle();
    expect(requests.length).toBe(1);
  });

  it('ignores the answer to a previous range', async () => {
    const { page, settle, pick } = await setup();
    let answerWeek: (history: History) => void = () => undefined;
    respond = (range) =>
      range === 'week'
        ? new Promise((resolve) => (answerWeek = resolve))
        : sampleHistory({ range: 'day' });
    await pick(7 * 24 * 3_600_000);
    await pick(24 * 3_600_000);
    expect(page.getAttribute('data-range')).toBe('day');
    answerWeek(sampleHistory({ range: 'week' }));
    await settle();
    expect(page.getAttribute('data-range')).toBe('day');
  });

  it('explains an empty range instead of drawing empty charts', async () => {
    const none = series([null, null, null]);
    respond = () =>
      sampleHistory({
        range: 'month',
        cpu: none,
        memory: none,
        diskRead: none,
        diskWrite: none,
        networkRx: none,
        networkTx: none,
      });
    const { page, find } = await setup();
    expect(find('history-empty')?.textContent).toContain('resume una hora');
    expect(page.querySelector('sp-chart')).toBeNull();
  });

  it('says why it failed and tries again', async () => {
    respond = () => Promise.reject('la base está ocupada');
    const { page, find, settle } = await setup();
    expect(find('history-error')?.textContent).toContain('la base está ocupada');
    respond = () => sampleHistory();
    find('history-error')?.querySelector('button')?.click();
    await settle();
    expect(find('history-error')).toBeNull();
    expect(page.querySelectorAll('sp-chart').length).toBe(4);
  });

  it('warns when nothing is being saved, and still shows what there is', async () => {
    status = { ...STATUS, state: { kind: 'disabled', reason: 'versión más nueva' } };
    const { page, find } = await setup();
    expect(find('history-notice')?.textContent).toContain('versión más nueva');
    expect(page.querySelectorAll('sp-chart').length).toBe(4);
  });

  it('zooms every chart at once and resets with the range', async () => {
    const { find, settle, pick } = await setup();
    expect(find<HTMLButtonElement>('zoom-reset')?.disabled).toBe(true);
    find('zoom-in')?.click();
    await settle();
    const zoom = { type: 'dataZoom', start: 25, end: 75 };
    expect(instance.dispatchAction.mock.calls).toEqual(
      Array.from({ length: 4 }, () => [zoom, { silent: true }]),
    );

    // Con el ratón sobre un gráfico, los otros tres lo siguen.
    instance.dispatchAction.mockClear();
    const [event, onZoom] = instance.on.mock.calls[0] as [string, (e: unknown) => void];
    expect(event).toBe('datazoom');
    onZoom({ batch: [{ start: 40, end: 50 }] });
    await settle();
    expect(instance.dispatchAction).toHaveBeenCalledTimes(3);

    await pick(24 * 3_600_000);
    expect(find<HTMLButtonElement>('zoom-reset')?.disabled).toBe(true);
    expect(instance.dispatchAction.mock.lastCall?.[0]).toMatchObject({ start: 0, end: 100 });
  });

  it('describes every state of the store', () => {
    const text = (change: Partial<StoreStatus>) => describeStatus({ ...STATUS, ...change });
    expect(text({})).toBeNull();
    expect(text({ state: { kind: 'starting' } })).toBeNull();
    expect(text({ state: { kind: 'otherInstance' } })).toContain('Otra ventana');
    expect(text({ state: { kind: 'failing', reason: 'disco lleno' } })).toContain('disco lleno');
    expect(text({ corruptCopy: 'x.corrupt' })).toContain('x.corrupt');
    expect(text({ lostWindows: 2 })).toContain('no se pudo guardar');
  });
});
