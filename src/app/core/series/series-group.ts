import { SeriesBuffer } from './series-buffer';

/**
 * Series que comparten el eje de tiempo: el valor `i` de cualquiera de ellas
 * corresponde a `times.at(i)`.
 *
 * Las claves pueden aparecer y desaparecer (un pendrive, una red Wi-Fi):
 * - una serie nueva empieza con huecos en las muestras anteriores;
 * - una que falta en una muestra recibe un hueco;
 * - una que ya solo tiene huecos se descarta, para que conectar y desconectar
 *   dispositivos no acumule series.
 */
export class SeriesGroup {
  readonly times: SeriesBuffer;
  private readonly series = new Map<string, SeriesBuffer>();

  constructor(readonly capacity: number) {
    this.times = new SeriesBuffer(capacity);
  }

  get length(): number {
    return this.times.length;
  }

  keys(): string[] {
    return [...this.series.keys()];
  }

  /** La serie de una clave, o `undefined` si no hay datos suyos en la ventana. */
  get(key: string): SeriesBuffer | undefined {
    return this.series.get(key);
  }

  push(tsMs: number, values: ReadonlyMap<string, number | null>): void {
    for (const [key, value] of values) {
      if (value !== null && !this.series.has(key)) this.series.set(key, this.emptySeries());
    }
    this.times.push(tsMs);
    for (const [key, buffer] of this.series) {
      const value = values.get(key) ?? null;
      buffer.push(value);
      if (value === null && buffer.isAllGaps()) this.series.delete(key);
    }
  }

  /** Serie nueva con un hueco por cada muestra que ya hay. */
  private emptySeries(): SeriesBuffer {
    const buffer = new SeriesBuffer(this.capacity);
    while (buffer.length < this.times.length) buffer.push(null);
    return buffer;
  }
}
