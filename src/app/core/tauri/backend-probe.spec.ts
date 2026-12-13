import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { BackendProbe } from './backend-probe';

// `mockIPC` sustituye al backend real solo dentro de estas pruebas (test double):
// la app nunca usa datos simulados (regla 7 del brief).
describe('BackendProbe', () => {
  let probe: BackendProbe;

  beforeEach(() => {
    TestBed.configureTestingModule({});
    probe = TestBed.inject(BackendProbe);
  });

  afterEach(() => clearMocks());

  it('stores the ping response and updates the tick from the channel', async () => {
    let channel: Channel<number> | undefined;
    mockIPC((cmd, payload) => {
      if (cmd === 'ping') return 'pong · systempulse-core 0.1.0';
      if (cmd === 'start_heartbeat') {
        channel = (payload as { onTick: Channel<number> }).onTick;
        return null;
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await probe.start();

    expect(probe.pong()).toBe('pong · systempulse-core 0.1.0');
    expect(probe.error()).toBeNull();
    expect(channel).toBeInstanceOf(Channel);

    // Simula dos mensajes del backend por el canal.
    channel?.onmessage(0);
    channel?.onmessage(1);
    expect(probe.tick()).toBe(1);
  });

  it('exposes an error when the backend rejects the call', async () => {
    mockIPC(() => {
      throw new Error('backend caído');
    });

    await probe.start();

    expect(probe.error()).toBe('backend caído');
    expect(probe.pong()).toBeNull();
  });
});
