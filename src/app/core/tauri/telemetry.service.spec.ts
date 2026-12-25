import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { TelemetryService } from './telemetry.service';

describe('TelemetryService', () => {
  afterEach(() => clearMocks());

  it('asks for the history with the names the Rust command expects', async () => {
    const calls: unknown[] = [];
    mockIPC((cmd, payload) => {
      calls.push([cmd, payload]);
      return {};
    });
    const service = TestBed.inject(TelemetryService);
    await service.getHistory('week');
    await service.getHistory('hour', 2, 3);
    expect(calls).toEqual([
      ['get_history', { range: 'week', disk: null, network: null }],
      ['get_history', { range: 'hour', disk: 2, network: 3 }],
    ]);
  });
});
