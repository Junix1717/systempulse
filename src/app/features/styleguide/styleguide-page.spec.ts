import { TestBed } from '@angular/core/testing';

import { ThemeService } from '../../core/theme/theme.service';
import { CHART_INIT } from '../../shared/components/echarts';
import { StyleguidePage } from './styleguide-page';

describe('StyleguidePage', () => {
  beforeEach(async () => {
    // jsdom no tiene canvas ni `ResizeObserver`.
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    const chart = { setOption: vi.fn(), resize: vi.fn(), dispose: vi.fn() };
    await TestBed.configureTestingModule({
      imports: [StyleguidePage],
      providers: [{ provide: CHART_INIT, useValue: () => chart }],
    }).compileComponents();
  });

  afterEach(() => vi.unstubAllGlobals());

  it('switches the theme from its buttons', async () => {
    const fixture = TestBed.createComponent(StyleguidePage);
    await fixture.whenStable();
    const el = fixture.nativeElement as HTMLElement;

    el.querySelector<HTMLButtonElement>('[data-testid="theme-dark"]')?.click();
    await fixture.whenStable();
    expect(TestBed.inject(ThemeService).resolved()).toBe('dark');
    expect(document.documentElement.dataset['theme']).toBe('dark');
    expect(el.querySelector('[data-testid="theme-dark"]')?.getAttribute('aria-pressed')).toBe(
      'true',
    );

    el.querySelector<HTMLButtonElement>('[data-testid="theme-light"]')?.click();
    await fixture.whenStable();
    expect(document.documentElement.dataset['theme']).toBe('light');
  });

  it('draws a gap in the sample charts instead of a zero', async () => {
    const fixture = TestBed.createComponent(StyleguidePage);
    await fixture.whenStable();
    const charts = (fixture.nativeElement as HTMLElement).querySelectorAll('sp-sparkline');
    // Dos tramos por gráfico: el hueco parte la línea.
    expect(charts[0].querySelectorAll('polyline').length).toBe(2);
  });

  it('explains every unavailable value', async () => {
    const fixture = TestBed.createComponent(StyleguidePage);
    await fixture.whenStable();
    const dashes = (fixture.nativeElement as HTMLElement).querySelectorAll('.sp-unavailable');
    expect(dashes.length).toBeGreaterThan(0);
    dashes.forEach((d) => expect(d.getAttribute('title')).toBeTruthy());
  });
});
