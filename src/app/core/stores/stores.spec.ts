import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { ProcessesPage } from '../../features/processes/processes-page';
import type { Snapshot } from '../generated/Snapshot';
import { TelemetryService } from '../tauri/telemetry.service';
import { testSnapshot } from '../tauri/testing';
import { SERIES_CAPACITY, TelemetryStore, seriesKey } from './telemetry.store';

/**
 * Backend simulado solo para estas pruebas (la app nunca usa datos simulados).
 * Cada `subscribe` abre un stream con el id siguiente.
 */
class FakeBackend {
  recent: Snapshot[] | Promise<Snapshot[]> = [];
  readonly opened: { topics: unknown; channel: Channel<Snapshot> }[] = [];
  readonly closed: number[] = [];
  subscribeGate: Promise<void> = Promise.resolve();

  install(): void {
    mockIPC(async (cmd, payload) => {
      if (cmd === 'get_recent') return this.recent;
      if (cmd === 'subscribe') {
        const args = payload as { topics: unknown; onSnapshot: Channel<Snapshot> };
        const id = this.opened.push({ topics: args.topics, channel: args.onSnapshot });
        await this.subscribeGate;
        return id;
      }
      if (cmd === 'unsubscribe') {
        this.closed.push((payload as { id: number }).id);
        return true;
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });
  }

  send(snapshot: Snapshot, stream = 0): void {
    this.opened[stream].channel.onmessage(snapshot);
  }
}

/** Una promesa que se resuelve desde fuera. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

const settle = () => new Promise((resolve) => setTimeout(resolve));

describe('telemetry stores', () => {
  let backend: FakeBackend;

  beforeEach(() => {
    backend = new FakeBackend();
    backend.install();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    clearMocks();
  });

  const cpuSeries = (store: TelemetryStore) => store.series.get(seriesKey.cpuTotal)?.toArray();

  it('updates with every message and subscribes only once', async () => {
    const store = TestBed.inject(TelemetryStore);
    await Promise.all([store.start(), store.start()]);
    await store.start();
    expect(backend.opened.map((s) => s.topics)).toEqual([[]]);
    expect(store.latest()).toBeNull();

    backend.send(testSnapshot(10, 1000));
    const revision = store.revision();
    backend.send(testSnapshot(null, 2000));
    expect(store.revision()).toBeGreaterThan(revision);
    expect(store.received()).toBe(2);
    expect(store.cpuTotalPct()).toBeNull();
    expect(cpuSeries(store)).toEqual([10, null]);
  });

  it('merges the preloaded history with live snapshots, without gaps or duplicates', async () => {
    const recent = deferred<Snapshot[]>();
    backend.recent = recent.promise;
    const store = TestBed.inject(TelemetryStore);
    const started = store.start();
    await settle();

    // La 3000 llega por el stream y también está en el historial.
    backend.send(testSnapshot(3, 3000));
    backend.send(testSnapshot(4, 4000));
    recent.resolve([testSnapshot(1, 1000), testSnapshot(2, 2000), testSnapshot(3, 3000)]);
    await started;

    expect(store.series.times.toArray()).toEqual([1000, 2000, 3000, 4000]);
    expect(cpuSeries(store)).toEqual([1, 2, 3, 4]);
    expect(store.cpuTotalPct()).toBe(4);
  });

  it('keeps updating when Windows sets the clock back', async () => {
    const store = TestBed.inject(TelemetryStore);
    await store.start();
    backend.send(testSnapshot(1, 9000));
    backend.send(testSnapshot(2, 5000));
    expect(store.cpuTotalPct()).toBe(2);
  });

  it('never keeps more samples than its capacity', async () => {
    backend.recent = Array.from({ length: SERIES_CAPACITY }, (_, i) => testSnapshot(1, i));
    const store = TestBed.inject(TelemetryStore);
    await store.start();
    for (let i = 0; i < 10; i++) backend.send(testSnapshot(2, SERIES_CAPACITY + i));
    expect(store.series.length).toBe(SERIES_CAPACITY);
    expect(cpuSeries(store)?.length).toBe(SERIES_CAPACITY);
  });

  it('fills the gap left while the window was minimized', async () => {
    const store = TestBed.inject(TelemetryStore);
    await store.start();
    backend.send(testSnapshot(1, 1000));
    backend.send(testSnapshot(2, 2000));

    // Minimizada de 3000 a 5000: el backend no envió nada, pero las muestró.
    const recent = deferred<Snapshot[]>();
    backend.recent = recent.promise;
    backend.send(testSnapshot(6, 6000));
    backend.send(testSnapshot(7, 7000));
    expect(store.cpuTotalPct()).toBe(2); // espera al historial para no desordenar
    recent.resolve([2000, 3000, 4000, 5000, 6000].map((ts) => testSnapshot(ts / 1000, ts)));
    await settle();

    expect(store.series.times.toArray()).toEqual([1000, 2000, 3000, 4000, 5000, 6000, 7000]);
    expect(cpuSeries(store)).toEqual([1, 2, 3, 4, 5, 6, 7]);
    expect(store.cpuTotalPct()).toBe(7);

    // Después, a ritmo normal, no vuelve a pedir el historial.
    const getRecent = vi.spyOn(TestBed.inject(TelemetryService), 'getRecent');
    backend.send(testSnapshot(8, 8000));
    expect(cpuSeries(store)?.at(-1)).toBe(8);
    expect(getRecent).not.toHaveBeenCalled();
  });

  it('does not take a slower interval or a clock change for a gap', async () => {
    const store = TestBed.inject(TelemetryStore);
    await store.start();
    const getRecent = vi.spyOn(TestBed.inject(TelemetryService), 'getRecent');
    for (const ts of [1000, 2000, 3000, 3500, 1000, 2000]) backend.send(testSnapshot(1, ts));
    // Ni el reloj que retrocede ni 1,4 s (por debajo de MIN_GAP_MS) cuentan como hueco.
    backend.send(testSnapshot(1, 3400));
    expect(getRecent).not.toHaveBeenCalled();
  });

  it('keeps the live data if the history cannot be read', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const failed = Promise.reject(new Error('sin historial'));
    failed.catch(() => undefined);
    backend.recent = failed;
    const store = TestBed.inject(TelemetryStore);
    await store.start();
    backend.send(testSnapshot(5, 1000));
    expect(store.cpuTotalPct()).toBe(5);
    expect(store.error()).toBeNull();
    expect(warn).toHaveBeenCalled();
  });

  it('opens the process stream with the view and closes it when leaving', async () => {
    const fixture = TestBed.createComponent(ProcessesPage);
    await fixture.whenStable();
    await settle();
    expect(backend.opened.map((s) => s.topics)).toEqual([['processes']]);
    expect(backend.closed).toEqual([]);

    fixture.destroy();
    await settle();
    expect(backend.closed).toEqual([1]);
  });

  it('closes the process stream even when leaving before the backend answers', async () => {
    const gate = deferred<void>();
    backend.subscribeGate = gate.promise;
    const fixture = TestBed.createComponent(ProcessesPage);
    await settle();
    fixture.destroy();
    await settle();
    expect(backend.closed).toEqual([]);

    gate.resolve();
    await settle();
    expect(backend.closed).toEqual([1]);
  });

  it('delivers nothing after closing a stream, and closes it only once', async () => {
    const received: Snapshot[] = [];
    const stream = TestBed.inject(TelemetryService).openStream([], (s) => received.push(s));
    await stream.ready;
    backend.send(testSnapshot(1));
    const closing = stream.close();
    backend.send(testSnapshot(2));
    await Promise.all([closing, stream.close()]);
    expect(received.length).toBe(1);
    expect(backend.closed).toEqual([1]);
  });
});
