import {
  CdkFixedSizeVirtualScroll,
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
} from '@angular/cdk/scrolling';
import {
  Component,
  ElementRef,
  computed,
  input,
  linkedSignal,
  model,
  viewChild,
} from '@angular/core';

import { NO_DATA } from '../pipes/format';

export type RowId = string | number;

export interface TableColumn<T> {
  key: string;
  label: string;
  /** Texto de la celda; `null` si no hay dato. */
  text: (row: T) => string | null;
  /** Valor por el que se ordena; los `null` van siempre al final. */
  sortValue: (row: T) => string | number | null;
  /** Alinea a la derecha y empieza ordenando de mayor a menor. */
  numeric?: boolean;
  /** Pista de CSS grid, por ejemplo `6rem`. */
  width?: string;
}

export interface TableSort {
  key: string;
  direction: 'asc' | 'desc';
}

/** Alto de fila en px (`--sp-row-height`): el scroll virtual necesita el número. */
export const ROW_HEIGHT = 32;

const collator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
let nextId = 0;

/** Copia ordenada. Los `null` quedan al final en los dos sentidos. */
export function sortRows<T>(
  rows: readonly T[],
  value: (row: T) => string | number | null,
  direction: TableSort['direction'],
): T[] {
  const sign = direction === 'asc' ? 1 : -1;
  return [...rows].sort((rowA, rowB) => {
    const a = value(rowA);
    const b = value(rowB);
    if (a === null || b === null) return Number(a === null) - Number(b === null);
    const order =
      typeof a === 'number' && typeof b === 'number'
        ? a - b
        : collator.compare(String(a), String(b));
    return sign * order;
  });
}

/**
 * Tabla virtualizada: solo crea las filas visibles, así que el DOM no crece con
 * el número de procesos. Ordena por columna y selecciona con el ratón o con el
 * teclado (flechas, Re Pág, Av Pág, Inicio y Fin).
 *
 * La selección es por `rowId`, no por posición: se mantiene aunque cada segundo
 * cambie el orden.
 */
@Component({
  selector: 'sp-data-table',
  imports: [CdkFixedSizeVirtualScroll, CdkVirtualForOf, CdkVirtualScrollViewport],
  styleUrl: './data-table.scss',
  templateUrl: './data-table.html',
})
export class DataTable<T> {
  readonly label = input.required<string>();
  readonly rows = input.required<readonly T[]>();
  readonly columns = input.required<readonly TableColumn<T>[]>();
  readonly rowId = input.required<(row: T) => RowId>();
  readonly emptyText = input('Sin resultados');
  readonly sort = model<TableSort | null>(null);
  readonly selected = model<RowId | null>(null);

  protected readonly rowHeight = ROW_HEIGHT;
  protected readonly noData = NO_DATA;
  private readonly idPrefix = `sp-table-${nextId++}`;
  private readonly grid = viewChild.required<ElementRef<HTMLElement>>('grid');
  private readonly viewport = viewChild.required(CdkVirtualScrollViewport);

  protected readonly template = computed(() =>
    this.columns()
      .map((column) => column.width ?? 'minmax(0, 1fr)')
      .join(' '),
  );

  protected readonly sorted = computed(() => {
    const sort = this.sort();
    const column = this.columns().find(({ key }) => key === sort?.key);
    return sort && column ? sortRows(this.rows(), column.sortValue, sort.direction) : this.rows();
  });

  protected readonly selectedIndex = computed(() => {
    const selected = this.selected();
    const id = this.rowId();
    return selected === null ? -1 : this.sorted().findIndex((row) => id(row) === selected);
  });

  /**
   * Última posición conocida, para seguir con el teclado si la fila desaparece.
   * Se actualiza al leerla, y la lee `activeId` en cada pintado.
   */
  private readonly cursor = linkedSignal<number, number>({
    source: this.selectedIndex,
    computation: (index, previous) => (index >= 0 ? index : (previous?.value ?? -1)),
  });

  protected readonly activeId = computed(() =>
    this.selectedIndex() < 0 ? null : this.domId(this.cursor()),
  );

  protected readonly trackRow = (_: number, row: T) => this.rowId()(row);

  protected domId(index: number): string {
    return `${this.idPrefix}-${index}`;
  }

  protected ariaSort(column: TableColumn<T>): 'ascending' | 'descending' | 'none' {
    const sort = this.sort();
    if (sort?.key !== column.key) return 'none';
    return sort.direction === 'asc' ? 'ascending' : 'descending';
  }

  protected toggleSort(column: TableColumn<T>): void {
    const sort = this.sort();
    const initial = column.numeric ? 'desc' : 'asc';
    const opposite = sort?.direction === 'asc' ? 'desc' : 'asc';
    this.sort.set({ key: column.key, direction: sort?.key === column.key ? opposite : initial });
  }

  /** Un solo listener para todas las filas, que el scroll virtual recicla. */
  protected onClick(event: Event): void {
    const row = (event.target as Element).closest<HTMLElement>('[data-index]');
    if (!row) return;
    this.select(Number(row.dataset['index']));
    this.grid().nativeElement.focus({ preventScroll: true });
  }

  protected onKeydown(event: KeyboardEvent): void {
    // Las teclas de los botones de la cabecera son suyas.
    if (event.target !== event.currentTarget) return;
    const last = this.sorted().length - 1;
    if (last < 0) return;
    const page = Math.max(1, Math.floor(this.viewport().getViewportSize() / ROW_HEIGHT) - 1);
    const current = this.cursor();
    const targets: Partial<Record<string, number>> = {
      // Si la fila seleccionada ya no está, la siguiente ocupa ahora su posición.
      ArrowDown: this.selectedIndex() < 0 ? current : current + 1,
      ArrowUp: current - 1,
      PageDown: current + page,
      PageUp: current - page,
      Home: 0,
      End: last,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const index = Math.min(Math.max(target, 0), last);
    this.select(index);
    this.reveal(index);
  }

  private select(index: number): void {
    const row = this.sorted()[index];
    if (row !== undefined) this.selected.set(this.rowId()(row));
  }

  /** Desplaza lo justo para que la fila se vea entera. */
  private reveal(index: number): void {
    const viewport = this.viewport();
    const top = index * ROW_HEIGHT;
    const offset = viewport.measureScrollOffset('top');
    const size = viewport.getViewportSize();
    if (top < offset) viewport.scrollToOffset(top);
    else if (top + ROW_HEIGHT > offset + size) viewport.scrollToOffset(top + ROW_HEIGHT - size);
  }
}
