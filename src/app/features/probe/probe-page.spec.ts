import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { StaticInfoStore } from '../../core/stores/static-info.store';
import { TelemetryStore } from '../../core/stores/telemetry.store';
import { TEST_STATIC_INFO, testSnapshot } from '../../core/tauri/testing';
import { ProbePage } from './probe-page';

describe('ProbePage', () => {
  afterEach(() => clearMocks());

  /** Monta la página con los stores ya arrancados (en la app lo hace el shell). */
  async function setup(ipc: Parameters<typeof mockIPC>[0]) {
    mockIPC(ipc);
    await TestBed.inject(StaticInfoStore).load();
    await TestBed.inject(TelemetryStore).start();
    const fixture = TestBed.createComponent(ProbePage);
    await fixture.whenStable();
    const page = fixture.nativeElement as HTMLElement;
    return (id: string) => page.querySelector(`[data-testid="${id}"]`)?.textContent?.trim();
  }

  it('shows the static info and a dash while there is no CPU value', async () => {
    const text = await setup((cmd) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      if (cmd === 'subscribe') return 1;
      return [testSnapshot(null)];
    });
    expect(text('probe-cpu-model')).toBe('CPU de prueba');
    expect(text('probe-cpu')).toBe('—');
    expect(text('probe-samples')).toBe('1');
  });

  it('shows why the backend is not available', async () => {
    const text = await setup(() => {
      throw new Error('backend caído');
    });
    expect(text('probe-error')).toContain('backend caído');
  });
});
