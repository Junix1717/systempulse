/**
 * Buffer circular de números de tamaño fijo: al llenarse, cada valor nuevo
 * sustituye al más antiguo.
 *
 * La memoria se reserva una sola vez (`Float64Array`), así que añadir una
 * muestra por segundo no crea basura. «Sin dato» se guarda como `NaN` (un
 * `Float64Array` no admite `null`) y se devuelve como `null`: un hueco nunca
 * es un 0.
 */
export class SeriesBuffer {
  private readonly values: Float64Array;
  /** Posición donde se escribe el siguiente valor. */
  private next = 0;
  private count = 0;

  constructor(readonly capacity: number) {
    if (!Number.isInteger(capacity) || capacity < 1) {
      throw new RangeError(`capacidad no válida: ${capacity}`);
    }
    this.values = new Float64Array(capacity);
  }

  get length(): number {
    return this.count;
  }

  push(value: number | null): void {
    this.values[this.next] = value ?? NaN;
    this.next = (this.next + 1) % this.capacity;
    if (this.count < this.capacity) this.count++;
  }

  /** Valor `index`, contando desde el más antiguo; `null` si es un hueco. */
  at(index: number): number | null {
    if (!Number.isInteger(index) || index < 0 || index >= this.count) {
      throw new RangeError(`índice fuera de la serie: ${index}`);
    }
    const start = (this.next - this.count + this.capacity) % this.capacity;
    const value = this.values[(start + index) % this.capacity];
    return Number.isNaN(value) ? null : value;
  }

  /** Copia del más antiguo al más nuevo. */
  toArray(): (number | null)[] {
    return Array.from({ length: this.count }, (_, i) => this.at(i));
  }

  /** Copia de los últimos `count` valores, o de los que haya. */
  tail(count: number): (number | null)[] {
    const start = Math.max(0, this.count - count);
    return Array.from({ length: this.count - start }, (_, i) => this.at(start + i));
  }

  /** `true` si no queda ningún valor, solo huecos. */
  isAllGaps(): boolean {
    for (let i = 0; i < this.count; i++) if (this.at(i) !== null) return false;
    return true;
  }
}
