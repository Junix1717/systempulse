import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { Snapshot } from '../generated/Snapshot';
import { BackendProbe } from './backend-probe';
import { TEST_STATIC_INFO, testSnapshot } from './testing';

// `mockIPC` sustituye al backend real solo dentro de estas pruebas (test double):
// la app nunca usa datos simulados (regla 7 del brief).
describe('BackendProbe', () => {
  let probe: BackendProbe;

  beforeEach(() => {
    TestBed.configureTestingModule({});
    probe = TestBed.inject(BackendProbe);
  });

  afterEach(() => clearMocks());

  it('loads the static info and receives snapshots through the channel', async () => {
    let channel: Channel<Snapshot> | undefined;
    let topics: unknown;
    mockIPC((cmd, payload) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      if (cmd === 'subscribe') {
        const args = payload as { topics: unknown; onSnapshot: Channel<Snapshot> };
        topics = args.topics;
        channel = args.onSnapshot;
        return 7;
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await probe.start();

    expect(probe.staticInfo()).toEqual(TEST_STATIC_INFO);
    expect(probe.streamId()).toBe(7);
    expect(probe.error()).toBeNull();
    expect(topics).toEqual([]);
    expect(channel).toBeInstanceOf(Channel);

    // Simula dos mensajes del backend por el canal.
    channel?.onmessage(testSnapshot(10));
    channel?.onmessage(testSnapshot(12.5));
    expect(probe.received()).toBe(2);
    expect(probe.snapshot()?.cpu.totalPct).toBe(12.5);
  });

  it('subscribes only once even if started again', async () => {
    let subscriptions = 0;
    mockIPC((cmd) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      if (cmd === 'subscribe') return ++subscriptions;
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await probe.start();
    await probe.start();
    await probe.start();

    expect(subscriptions).toBe(1);
    expect(probe.streamId()).toBe(1);
  });

  it('exposes an error when the backend rejects the call', async () => {
    mockIPC(() => {
      throw new Error('backend caído');
    });

    await probe.start();

    expect(probe.error()).toBe('backend caído');
    expect(probe.staticInfo()).toBeNull();
    expect(probe.streamId()).toBeNull();
  });
});
