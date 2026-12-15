import {
  BitsPipe,
  BytesPipe,
  DurationPipe,
  FrequencyPipe,
  PercentPipe,
  RatePipe,
} from './format-pipes';
import {
  formatBits,
  formatBytes,
  formatDuration,
  formatFrequency,
  formatPercent,
  formatRate,
} from './format';

const GIB = 1024 ** 3;
/** Los textos llevan un espacio que no se parte; aquí se compara con uno normal. */
const plain = (text: string | null) => text?.replaceAll(' ', ' ') ?? null;

describe('format', () => {
  it('uses binary units labelled like Task Manager, or decimal ones', () => {
    expect(plain(formatBytes(0))).toBe('0 B');
    expect(plain(formatBytes(1023))).toBe('1023 B');
    expect(plain(formatBytes(1536))).toBe('1,5 KB');
    expect(plain(formatBytes(16 * GIB))).toBe('16,0 GB');
    expect(plain(formatBytes(16 * GIB, 'decimal'))).toBe('17,2 GB');
    expect(plain(formatRate(12.4 * 1024 ** 2))).toBe('12,4 MB/s');
  });

  it('moves to the next unit when rounding reaches it', () => {
    expect(plain(formatBytes(1023.96 * 1024 ** 2))).toBe('1,0 GB');
    expect(plain(formatBytes(1023.6))).toBe('1,0 KB');
    expect(plain(formatBits(999_990 / 8))).toBe('1,0 Mbps');
  });

  it('stays in the largest unit instead of running out of them', () => {
    expect(plain(formatBytes(5000 * 1024 ** 5))).toBe('5000,0 PB');
  });

  it('converts bytes per second to bits per second', () => {
    expect(plain(formatBits(0))).toBe('0,0 Kbps');
    expect(plain(formatBits(7000))).toBe('56,0 Kbps');
    expect(plain(formatBits(1_000_000))).toBe('8,0 Mbps');
  });

  it('formats percentages, frequencies and uptime', () => {
    expect(plain(formatPercent(23.44))).toBe('23,4 %');
    expect(plain(formatPercent(23.44, 0))).toBe('23 %');
    expect(plain(formatFrequency(2611))).toBe('2,61 GHz');
    expect(formatDuration(((2 * 24 + 3) * 3600 + 4 * 60 + 5) * 1000 + 999)).toBe('2:03:04:05');
    expect(formatDuration(0)).toBe('0:00:00:00');
  });

  it('never turns a missing value into a zero', () => {
    const formats = [
      formatBytes,
      formatRate,
      formatBits,
      formatPercent,
      formatFrequency,
      formatDuration,
    ];
    for (const format of formats) {
      for (const missing of [null, undefined, NaN, Infinity]) expect(format(missing)).toBeNull();
    }
    expect(formatDuration(-1)).toBeNull();
  });

  it('shows a dash from every pipe when there is no data', () => {
    const pipes = [
      new BytesPipe(),
      new RatePipe(),
      new BitsPipe(),
      new PercentPipe(),
      new FrequencyPipe(),
      new DurationPipe(),
    ];
    for (const pipe of pipes) expect(pipe.transform(null)).toBe('—');
    expect(plain(new BytesPipe().transform(1e9, 'decimal'))).toBe('1,0 GB');
  });
});
