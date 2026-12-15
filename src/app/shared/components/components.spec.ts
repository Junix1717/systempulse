import { Type } from '@angular/core';
import { TestBed } from '@angular/core/testing';

import { CoreGrid } from './core-grid';
import { Gauge } from './gauge';
import { lineSegments } from './line-segments';
import { MetricCard } from './metric-card';
import { Sparkline } from './sparkline';
import { Unavailable } from './unavailable';

async function render<T>(type: Type<T>, inputs: Record<string, unknown>): Promise<HTMLElement> {
  const fixture = TestBed.createComponent(type);
  for (const [name, value] of Object.entries(inputs)) fixture.componentRef.setInput(name, value);
  await fixture.whenStable();
  return fixture.nativeElement as HTMLElement;
}

const polylines = (el: HTMLElement) =>
  [...el.querySelectorAll('polyline')].map((line) => line.getAttribute('points'));

describe('lineSegments', () => {
  const scale = { points: 5, max: 100, width: 40, height: 10 };

  it('splits the line at a gap instead of drawing a zero', () => {
    expect(lineSegments([100, 50, null, 0, 100], scale)).toEqual([
      '0.0,0.0 10.0,5.0',
      '30.0,10.0 40.0,0.0',
    ]);
  });

  it('keeps an isolated sample visible', () => {
    expect(lineSegments([null, null, 50, null, null], scale)).toEqual(['20.0,5.0 20.0,5.0']);
  });

  it('aligns a short series to the right and keeps only the newest samples', () => {
    expect(lineSegments([0, 100], scale)).toEqual(['30.0,10.0 40.0,0.0']);
    expect(lineSegments([100, 100, 0, 0, 0, 0, 0], scale)[0]).not.toContain(',0.0');
  });

  it('draws nothing without data and clamps values out of range', () => {
    expect(lineSegments([], scale)).toEqual([]);
    expect(lineSegments([null, null], scale)).toEqual([]);
    expect(lineSegments([-5, 120], scale)).toEqual(['30.0,10.0 40.0,0.0']);
  });
});

describe('Sparkline', () => {
  it('adjusts the scale to the data only when there is no fixed maximum', async () => {
    const inputs = { values: [0, 20], resource: 'disk', points: 2 };
    expect(polylines(await render(Sparkline, inputs))).toEqual(['0.0,40.0 200.0,0.0']);
    expect(polylines(await render(Sparkline, { ...inputs, max: 100 }))).toEqual([
      '0.0,40.0 200.0,32.0',
    ]);
  });

  it('draws a series of zeros at the bottom', async () => {
    const el = await render(Sparkline, { values: [0, 0], resource: 'network', points: 2 });
    expect(polylines(el)).toEqual(['0.0,40.0 200.0,40.0']);
  });
});

describe('Gauge', () => {
  const inputs = { label: 'Memoria', resource: 'memory' };

  it('draws the arc of the percentage', async () => {
    const el = await render(Gauge, { ...inputs, value: 25 });
    expect(el.querySelector('.gauge__arc')?.getAttribute('stroke-dasharray')).toBe('25 100');
    expect(el.textContent).toContain('25,0 %');
  });

  it('closes the ring at 100 % without a seam', async () => {
    const el = await render(Gauge, { ...inputs, value: 100 });
    expect(el.querySelector('.gauge__arc')?.hasAttribute('stroke-dasharray')).toBe(false);
  });

  it('tells a missing value apart from 0 %', async () => {
    const zero = await render(Gauge, { ...inputs, value: 0 });
    expect(zero.textContent).toContain('0,0 %');
    expect(zero.querySelector('.gauge__arc')).toBeNull();

    const missing = await render(Gauge, { ...inputs, value: null, reason: 'Sin driver' });
    expect(missing.textContent).not.toContain('%');
    expect(missing.querySelector('.sp-unavailable')?.getAttribute('title')).toBe('Sin driver');
    expect(missing.querySelector('.gauge__track--empty')).not.toBeNull();
  });
});

describe('MetricCard', () => {
  const inputs = { title: 'CPU', resource: 'cpu', series: [10, null, 30], secondary: '2,61 GHz' };

  it('shows the title, the values and the sparkline', async () => {
    const el = await render(MetricCard, { ...inputs, value: '30,0 %' });
    expect(el.querySelector('h2')?.textContent).toBe('CPU');
    expect(el.querySelector('.sp-value')?.textContent?.trim()).toBe('30,0 %');
    expect(el.textContent).toContain('2,61 GHz');
    expect(polylines(el).length).toBe(2);
  });

  it('explains a missing value', async () => {
    const el = await render(MetricCard, { ...inputs, value: null, reason: 'Sin dato' });
    expect(el.querySelector('.sp-unavailable')?.getAttribute('title')).toBe('Sin dato');
  });
});

describe('CoreGrid', () => {
  const cells = (el: HTMLElement) => [...el.querySelectorAll<HTMLElement>('.cores__cell')];
  const kinds = (el: HTMLElement) =>
    [...el.querySelectorAll('abbr')].map((abbr) => abbr.textContent);

  it('labels P and E cores only on hybrid CPUs', async () => {
    const usage = [10, 20, 30];
    const hybrid = await render(CoreGrid, { usage, count: 3, baseMhz: [1700, 1700, 1200] });
    expect(kinds(hybrid)).toEqual(['P', 'P', 'E']);
    const uniform = await render(CoreGrid, { usage, count: 3, baseMhz: [3000, 3000, 3000] });
    expect(kinds(uniform)).toEqual([]);
    expect(kinds(await render(CoreGrid, { usage, count: 3 }))).toEqual([]);
  });

  it('shows gaps as unavailable, even if the whole list is empty', async () => {
    const el = await render(CoreGrid, { usage: [0, null], count: 2 });
    expect(cells(el)[0].textContent).toContain('0 %');
    expect(cells(el)[1].textContent).not.toContain('%');
    const empty = await render(CoreGrid, { usage: [], count: 12 });
    expect(empty.querySelectorAll('.cores__cell--empty').length).toBe(12);
  });

  it('scales to 64 processors', async () => {
    const usage = Array.from({ length: 64 }, (_, i) => i);
    expect(cells(await render(CoreGrid, { usage, count: 64 })).length).toBe(64);
  });
});

describe('Unavailable', () => {
  it('gives the reason to the mouse and to screen readers', async () => {
    const el = await render(Unavailable, { reason: 'No disponible sin driver' });
    expect(el.querySelector('[title="No disponible sin driver"]')).not.toBeNull();
    expect(el.querySelector('.sp-visually-hidden')?.textContent).toBe('No disponible sin driver');
  });
});
