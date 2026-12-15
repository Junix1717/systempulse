/** Recurso medido; su color (`--sp-<recurso>`) es el mismo en todas las vistas. */
export type Resource = 'cpu' | 'memory' | 'disk' | 'network';

export interface LineScale {
  /** Muestras que caben a lo ancho. Si hay menos, la línea se alinea a la derecha. */
  points: number;
  /** Valor que toca el borde superior. */
  max: number;
  width: number;
  height: number;
}

/**
 * Tramos continuos de una serie, como `points` de `<polyline>`. Un hueco
 * (`null`) parte la línea: nunca se dibuja como 0.
 */
export function lineSegments(
  values: readonly (number | null)[],
  { points, max, width, height }: LineScale,
): string[] {
  const visible = values.slice(-points);
  const step = points > 1 ? width / (points - 1) : 0;
  const offset = points - visible.length;
  const segments: string[] = [];
  let current: string[] = [];

  const close = () => {
    // Una muestra suelta entre dos huecos: repetir el punto hace que se vea.
    if (current.length === 1) current.push(current[0]);
    if (current.length) segments.push(current.join(' '));
    current = [];
  };

  visible.forEach((value, i) => {
    if (value === null) return close();
    const ratio = max > 0 ? Math.min(Math.max(value / max, 0), 1) : 0;
    const x = (offset + i) * step;
    current.push(`${x.toFixed(1)},${((1 - ratio) * height).toFixed(1)}`);
  });
  close();
  return segments;
}
