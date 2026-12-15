import { TestBed } from '@angular/core/testing';

import { DataTable, ROW_HEIGHT, TableColumn, sortRows } from './data-table';

interface Row {
  id: number;
  name: string;
  cpu: number | null;
}

const VISIBLE_ROWS = 10;

describe('sortRows', () => {
  it('keeps missing values last in both directions', () => {
    const value = (n: number | null) => n;
    expect(sortRows([2, null, 10, 1], value, 'asc')).toEqual([1, 2, 10, null]);
    expect(sortRows([2, null, 10, 1], value, 'desc')).toEqual([10, 2, 1, null]);
  });

  it('ignores case and does not change the original', () => {
    const rows = ['b', 'A', 'c'];
    expect(sortRows(rows, (text) => text, 'asc')).toEqual(['A', 'b', 'c']);
    expect(rows).toEqual(['b', 'A', 'c']);
  });
});

describe('DataTable', () => {
  const columns: TableColumn<Row>[] = [
    { key: 'name', label: 'Nombre', text: (r) => r.name, sortValue: (r) => r.name },
    {
      key: 'cpu',
      label: 'CPU',
      numeric: true,
      text: (r) => (r.cpu === null ? null : `${r.cpu} %`),
      sortValue: (r) => r.cpu,
    },
  ];
  const makeRows = (count: number): Row[] =>
    Array.from({ length: count }, (_, id) => ({ id, name: `p${id}`, cpu: id + 1 }));

  beforeEach(() => {
    // jsdom no calcula tamaños: sin alto, el scroll virtual no pintaría filas.
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(
      VISIBLE_ROWS * ROW_HEIGHT,
    );
    // Tampoco implementa `scrollTo`.
    HTMLElement.prototype.scrollTo = vi.fn();
  });

  afterEach(() => vi.restoreAllMocks());

  async function render(rows: Row[]) {
    const fixture = TestBed.createComponent(DataTable<Row>);
    fixture.componentRef.setInput('label', 'Procesos');
    fixture.componentRef.setInput('columns', columns);
    fixture.componentRef.setInput('rowId', (row: Row) => row.id);
    fixture.componentRef.setInput('rows', rows);
    // El scroll virtual mide y pinta en `requestAnimationFrame`.
    const settle = async () => {
      await fixture.whenStable();
      await new Promise((resolve) => setTimeout(resolve, 40));
      await fixture.whenStable();
    };
    await settle();
    const el = fixture.nativeElement as HTMLElement;
    const grid = el.querySelector<HTMLElement>('[role="grid"]')!;
    return {
      fixture,
      el,
      grid,
      settle,
      rendered: () => [...el.querySelectorAll<HTMLElement>('[data-index]')],
      press: async (key: string) => {
        grid.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
        await settle();
      },
      sortBy: async (key: string) => {
        el.querySelector<HTMLElement>(`[data-sort="${key}"]`)!.click();
        await settle();
      },
    };
  }

  it('creates only the visible rows but announces all of them', async () => {
    const { grid, rendered } = await render(makeRows(500));
    expect(rendered().length).toBeGreaterThanOrEqual(VISIBLE_ROWS);
    expect(rendered().length).toBeLessThan(50);
    expect(grid.getAttribute('aria-rowcount')).toBe('501');
  });

  it('sorts by a column, numbers from the highest, and toggles the direction', async () => {
    const { el, rendered, sortBy } = await render(makeRows(30));
    await sortBy('cpu');
    expect(rendered()[0].textContent).toContain('30 %');
    const header = el.querySelector('[data-sort="cpu"]')!.parentElement!;
    expect(header.getAttribute('aria-sort')).toBe('descending');
    await sortBy('cpu');
    expect(rendered()[0].textContent).toContain('p0');
    expect(header.getAttribute('aria-sort')).toBe('ascending');
    await sortBy('name');
    expect(header.getAttribute('aria-sort')).toBe('none');
  });

  it('keeps the selection on the same row when the order changes', async () => {
    const { fixture, el, rendered, settle, sortBy } = await render(makeRows(5));
    rendered()[1].click();
    await settle();
    expect(fixture.componentInstance.selected()).toBe(1);
    await sortBy('cpu');
    const selected = el.querySelector<HTMLElement>('[aria-selected="true"]');
    expect(selected?.textContent).toContain('p1');
    expect(selected?.dataset['index']).toBe('3');
  });

  it('moves the selection with the keyboard without leaving the table', async () => {
    const { fixture, grid, press } = await render(makeRows(30));
    const selected = () => fixture.componentInstance.selected();
    await press('ArrowDown');
    expect(selected()).toBe(0);
    expect(grid.getAttribute('aria-activedescendant')).toMatch(/-0$/);
    await press('ArrowUp');
    expect(selected()).toBe(0);
    await press('PageDown');
    expect(selected()).toBe(VISIBLE_ROWS - 1);
    await press('End');
    expect(selected()).toBe(29);
    await press('ArrowDown');
    expect(selected()).toBe(29);
    await press('Home');
    expect(selected()).toBe(0);
  });

  it('continues from the same place when the selected row disappears', async () => {
    const { fixture, press, settle } = await render(makeRows(10));
    for (let i = 0; i < 5; i++) await press('ArrowDown');
    expect(fixture.componentInstance.selected()).toBe(4);
    fixture.componentRef.setInput(
      'rows',
      makeRows(10).filter((row) => row.id !== 4),
    );
    await settle();
    await press('ArrowDown');
    expect(fixture.componentInstance.selected()).toBe(5);
    await press('ArrowUp');
    expect(fixture.componentInstance.selected()).toBe(3);
  });

  it('shows a dash for a missing value and a message without rows', async () => {
    const missing = await render([{ id: 1, name: 'System', cpu: null }]);
    expect(missing.rendered()[0].textContent).toContain('—');
    const empty = await render([]);
    expect(empty.el.textContent).toContain('Sin resultados');
  });
});
