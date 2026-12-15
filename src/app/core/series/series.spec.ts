import { SeriesBuffer } from './series-buffer';
import { SeriesGroup } from './series-group';

describe('SeriesBuffer', () => {
  it('never exceeds its capacity and keeps the newest values in order', () => {
    const buffer = new SeriesBuffer(3);
    expect(buffer.toArray()).toEqual([]);
    for (let i = 1; i <= 7; i++) {
      buffer.push(i);
      expect(buffer.length).toBe(Math.min(i, 3));
    }
    expect(buffer.toArray()).toEqual([5, 6, 7]);
    expect(buffer.at(0)).toBe(5);
  });

  it('keeps a gap different from a zero', () => {
    const buffer = new SeriesBuffer(3);
    buffer.push(0);
    buffer.push(null);
    expect(buffer.toArray()).toEqual([0, null]);
    expect(buffer.isAllGaps()).toBe(false);
  });

  it('copies only the newest values', () => {
    const buffer = new SeriesBuffer(4);
    for (const value of [1, 2, null, 4, 5]) buffer.push(value);
    expect(buffer.tail(2)).toEqual([4, 5]);
    expect(buffer.tail(3)).toEqual([null, 4, 5]);
    expect(buffer.tail(10)).toEqual([2, null, 4, 5]);
  });

  it('rejects invalid capacities and indexes', () => {
    expect(() => new SeriesBuffer(0)).toThrow(RangeError);
    expect(() => new SeriesBuffer(2).at(0)).toThrow(RangeError);
  });
});

describe('SeriesGroup', () => {
  const values = (entries: Record<string, number | null>) => new Map(Object.entries(entries));

  it('aligns every series with the times when devices come and go', () => {
    const group = new SeriesGroup(10);
    group.push(1, values({ c: 1 }));
    group.push(2, values({ c: 2, usb: 20 }));
    group.push(3, values({ c: 3 }));
    expect(group.times.toArray()).toEqual([1, 2, 3]);
    expect(group.get('c')?.toArray()).toEqual([1, 2, 3]);
    expect(group.get('usb')?.toArray()).toEqual([null, 20, null]);
  });

  it('drops a series once its last value leaves the window', () => {
    const group = new SeriesGroup(3);
    group.push(1, values({ c: 1, usb: 10 }));
    group.push(2, values({ c: 2 }));
    group.push(3, values({ c: 3 }));
    expect(group.keys()).toEqual(['c', 'usb']);
    group.push(4, values({ c: 4 }));
    expect(group.keys()).toEqual(['c']);
    expect(group.length).toBe(3);
  });
});
