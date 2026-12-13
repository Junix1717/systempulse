import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { App } from './app';

describe('App', () => {
  beforeEach(async () => {
    // Backend simulado solo para la prueba (ver backend-probe.spec.ts).
    mockIPC((cmd) => (cmd === 'ping' ? 'pong · test' : null));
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

  it('should render the ping response from the backend', async () => {
    const fixture = TestBed.createComponent(App);
    await fixture.whenStable();
    const compiled = fixture.nativeElement as HTMLElement;
    expect(compiled.querySelector('[data-testid="probe-pong"]')?.textContent).toContain(
      'pong · test',
    );
  });
});
