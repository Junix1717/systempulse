import { TestBed } from '@angular/core/testing';

import { ThemeService } from '../../core/theme/theme.service';
import { Chart, ChartSeries, historyLabel } from './chart';
import { BITS_SCALE, PERCENT_SCALE, rateScale } from './chart-scale';
import { CHART_INIT } from './echarts';

interface Option {
  xAxis: { min: number; max: number };
  yAxis: { max: number; interval: number };
  series: {
    name: string;
    data: [number, number | null][];
    connectNulls: boolean;
    showSymbol: boolean;
  }[];
}

it('historyLabel shows the date at midnight and the time otherwise', () => {
  expect(historyLabel(new Date(2026, 11, 25).getTime())).toBe('25 dic');
  expect(historyLabel(new Date(2026, 11, 25, 13, 5).getTime())).toBe('13:05');
  expect(historyLabel(new Date(2026, 11, 25, 0, 0, 5).getTime())).toBe('0:00:05');
});

describe('Chart', () => {
  const instance = { setOption: vi.fn(), resize: vi.fn(), dispose: vi.fn() };
  const init = vi.fn(() => instance);
  const disconnect = vi.fn();
  let onResize: () => void;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(callback: () => void) {
          onResize = callback;
        }
        observe = vi.fn();
        disconnect = disconnect;
      },
    );
    TestBed.configureTestingModule({ providers: [{ provide: CHART_INIT, useValue: init }] });
  });

  afterEach(() => vi.unstubAllGlobals());

  const cpu = (values: (number | null)[]): ChartSeries => ({
    name: 'CPU',
    resource: 'cpu',
    values,
  });
  const option = () => instance.setOption.mock.lastCall?.[0] as Option;

  async function render(times: number[], series: ChartSeries[]) {
    const fixture = TestBed.createComponent(Chart);
    fixture.componentRef.setInput('label', 'Uso de CPU');
    fixture.componentRef.setInput('scale', PERCENT_SCALE);
    fixture.componentRef.setInput('times', times);
    fixture.componentRef.setInput('series', series);
    await fixture.whenStable();
    return fixture;
  }

  it('updates the same instance and disposes of it', async () => {
    const fixture = await render([1000], [cpu([10])]);
    const before = instance.setOption.mock.calls.length;
    fixture.componentRef.setInput('times', [1000, 2000]);
    fixture.componentRef.setInput('series', [cpu([10, 20])]);
    await fixture.whenStable();

    expect(init).toHaveBeenCalledTimes(1);
    expect(instance.setOption).toHaveBeenCalledTimes(before + 1);
    expect(option().series[0].data).toEqual([
      [1000, 10],
      [2000, 20],
    ]);

    onResize();
    expect(instance.resize).toHaveBeenCalledTimes(1);
    expect(instance.dispose).not.toHaveBeenCalled();
    fixture.destroy();
    expect(instance.dispose).toHaveBeenCalledTimes(1);
    expect(disconnect).toHaveBeenCalledTimes(1);
  });

  it('keeps gaps as gaps and makes isolated samples visible', async () => {
    const fixture = await render([1, 2, 3, 4], [cpu([5, 6, null, 0])]);
    expect(option().series[0].data.map(([, value]) => value)).toEqual([5, 6, null, 0]);
    expect(option().series[0].connectNulls).toBe(false);
    expect(option().series[0].showSymbol).toBe(true);
    fixture.componentRef.setInput('series', [cpu([5, 6, 7, 0])]);
    await fixture.whenStable();
    expect(option().series[0].showSymbol).toBe(false);
  });

  it('marks the flagged samples, but not the gaps', async () => {
    await render([1, 2, 3], [{ ...cpu([5, null, 7]), marked: [false, true, true] }]);
    const data = option().series[0].data as unknown[];
    expect(data[0]).toEqual([1, 5]);
    expect(data[1]).toEqual([2, null]);
    expect(data[2]).toMatchObject({ value: [3, 7], symbol: 'emptyCircle' });
    expect(option().series[0].showSymbol).toBe(true);
  });

  it('shows only the time window, ending at the newest sample', async () => {
    await render([0, 50_000, 100_000], [cpu([1, 2, 3])]);
    expect(option().xAxis).toMatchObject({ min: 40_000, max: 100_000 });
    expect(option().series[0].data.length).toBe(2);
  });

  it('replaces the removed series and repaints with the theme', async () => {
    const fixture = await render([1], [cpu([1])]);
    expect(instance.setOption.mock.lastCall?.[1]).toEqual({ replaceMerge: ['series'] });
    const before = instance.setOption.mock.calls.length;
    const theme = TestBed.inject(ThemeService);
    theme.mode.set(theme.resolved() === 'dark' ? 'light' : 'dark');
    await fixture.whenStable();
    expect(instance.setOption.mock.calls.length).toBeGreaterThan(before);
    expect(init).toHaveBeenCalledTimes(1);
  });

  it('describes itself and shows a legend only with several series', async () => {
    const fixture = await render([1], [cpu([1])]);
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector('[role="img"]')?.getAttribute('aria-label')).toBe('Uso de CPU');
    expect(el.querySelector('.chart__legend')).toBeNull();
    fixture.componentRef.setInput('series', [
      cpu([1]),
      { ...cpu([2]), name: 'Otra', dashed: true },
    ]);
    await fixture.whenStable();
    expect(el.querySelectorAll('.chart__legend li').length).toBe(2);
  });

  it('leaves the plain wheel to the page and gives Ctrl + wheel to the chart', async () => {
    const received: boolean[] = [];
    const listening = {
      ...instance,
      on: vi.fn(),
      dispatchAction: vi.fn(),
    };
    init.mockImplementationOnce(((element: HTMLElement) => {
      const canvas = element.appendChild(document.createElement('canvas'));
      canvas.addEventListener('wheel', (event) => received.push(event.ctrlKey));
      return listening;
    }) as never);
    const fixture = TestBed.createComponent(Chart);
    fixture.componentRef.setInput('label', 'Historial');
    fixture.componentRef.setInput('scale', PERCENT_SCALE);
    fixture.componentRef.setInput('times', [1]);
    fixture.componentRef.setInput('series', [cpu([1])]);
    fixture.componentRef.setInput('historical', true);
    await fixture.whenStable();
    const canvas = (fixture.nativeElement as HTMLElement).querySelector('canvas');
    for (const ctrlKey of [false, true]) {
      canvas?.dispatchEvent(new WheelEvent('wheel', { ctrlKey, bubbles: true }));
    }
    expect(received).toEqual([true]);
  });

  it('draws only the axes without data', async () => {
    await render([], []);
    expect(option().series).toEqual([]);
    expect(option().yAxis).toMatchObject({ max: 100, interval: 25 });
  });
});

describe('chart scales', () => {
  const MIB = 1024 ** 2;

  it('keeps percentages between 0 and 100', () => {
    expect(PERCENT_SCALE.ceiling(3)).toBe(100);
  });

  it('rounds the maximum in the unit that is shown', () => {
    expect(rateScale().ceiling(13 * MIB)).toBe(16 * MIB);
    expect(rateScale().ceiling(1000 * MIB)).toBe(1024 * MIB);
    expect(rateScale('decimal').ceiling(13e6)).toBe(20e6);
    expect(BITS_SCALE.ceiling(13e6 / 8)).toBe(20e6 / 8);
    expect(BITS_SCALE.ceiling(900e3 / 8)).toBe(1e6 / 8);
  });

  it('never goes below a minimum, so idle noise is not a spike', () => {
    expect(rateScale().ceiling(0)).toBe(128 * 1024);
    expect(rateScale().ceiling(5)).toBe(128 * 1024);
    expect(BITS_SCALE.ceiling(0)).toBe(80_000 / 8);
  });
});
