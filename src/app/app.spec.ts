import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { App } from './app';
import { TEST_STATIC_INFO } from './core/tauri/testing';

describe('App', () => {
  beforeEach(async () => {
    // Backend simulado solo para la prueba (ver backend-probe.spec.ts).
    mockIPC((cmd) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      if (cmd === 'subscribe') return 1;
      return null;
    });
    await TestBed.configureTestingModule({
      imports: [App],
    }).compileComponents();
  });

  afterEach(() => clearMocks());

  it('should create the app', () => {
    const fixture = TestBed.createComponent(App);
    const app = fixture.componentInstance;
    expect(app).toBeTruthy();
  });

  it('should render title', async () => {
    const fixture = TestBed.createComponent(App);
    await fixture.whenStable();
    const compiled = fixture.nativeElement as HTMLElement;
    expect(compiled.querySelector('h1')?.textContent).toContain('SystemPulse');
  });

  it('should render the static info and a dash while there is no snapshot', async () => {
    const fixture = TestBed.createComponent(App);
    await fixture.whenStable();
    const compiled = fixture.nativeElement as HTMLElement;
    expect(compiled.querySelector('[data-testid="probe-cpu-model"]')?.textContent).toContain(
      'CPU de prueba',
    );
    expect(compiled.querySelector('[data-testid="probe-cpu"]')?.textContent).toBe('—');
  });
});
