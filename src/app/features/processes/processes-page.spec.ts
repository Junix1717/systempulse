import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import type { ProcessDetail } from '../../core/generated/ProcessDetail';
import type { ProcessMetrics } from '../../core/generated/ProcessMetrics';
import type { Snapshot } from '../../core/generated/Snapshot';
import { testSnapshot } from '../../core/tauri/testing';
import { ROW_HEIGHT } from '../../shared/components/data-table';
import { ProcessesPage, formatStart, matchesQuery } from './processes-page';

const MIB = 1024 ** 2;

const proc = (pid: number, name: string, cpuPct: number | null, mib: number): ProcessMetrics => ({
  pid,
  name,
  cpuPct,
  memoryBytes: mib * MIB,
});

const LIST = [
  proc(4, 'System', 0.1, 1),
  proc(1200, 'explorer.exe', 1.5, 120),
  proc(5300, 'chrome.exe', 12.25, 300),
  proc(5310, 'chrome.exe', null, 80),
  proc(820, 'svchost.exe', 0, 20),
];

function sample(processes: ProcessMetrics[]): Snapshot {
  const snapshot = testSnapshot(10, 1000);
  snapshot.processes = processes;
  return snapshot;
}

const plain = (text?: string | null) =>
  text?.replaceAll('\u00a0', ' ').replace(/\s+/g, ' ').trim() ?? null;

describe('matchesQuery', () => {
  it('finds by name ignoring case, or by the start of the PID', () => {
    const chrome = proc(5300, 'chrome.exe', 1, 1);
    expect(matchesQuery(chrome, '')).toBe(true);
    expect(matchesQuery(chrome, ' CHROME ')).toBe(true);
    expect(matchesQuery(chrome, '53')).toBe(true);
    expect(matchesQuery(chrome, '300')).toBe(false);
    expect(matchesQuery(proc(1, 'app2024.exe', 1, 1), '2024')).toBe(true);
  });

  it('formats the start time, or nothing without it', () => {
    expect(formatStart(null)).toBeNull();
    expect(formatStart(Date.UTC(2026, 11, 17, 12))).toMatch(/\d{1,2}:\d{2}:\d{2}/);
  });
});

describe('ProcessesPage', () => {
  let channel: Channel<Snapshot>;
  let details: Record<number, ProcessDetail | null>;
  let detailCalls: number[];

  beforeEach(() => {
    // jsdom no calcula tamaños: sin alto, el scroll virtual no pintaría filas.
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(20 * ROW_HEIGHT);
    HTMLElement.prototype.scrollTo = vi.fn();
    details = {};
    detailCalls = [];
  });

  afterEach(() => {
    vi.restoreAllMocks();
    clearMocks();
  });

  async function setup() {
    mockIPC((cmd, payload) => {
      if (cmd === 'subscribe') {
        channel = (payload as { onSnapshot: Channel<Snapshot> }).onSnapshot;
        return 7;
      }
      if (cmd === 'get_process_detail') {
        const { pid } = payload as { pid: number };
        detailCalls.push(pid);
        if (pid === 666) throw new Error('fallo del backend');
        return details[pid] ?? null;
      }
      return true;
    });
    const fixture = TestBed.createComponent(ProcessesPage);
    const page = fixture.nativeElement as HTMLElement;
    const settle = async () => {
      for (let i = 0; i < 3; i++) {
        await fixture.whenStable();
        await new Promise((resolve) => requestAnimationFrame(resolve));
      }
    };
    await settle();
    const send = async (processes: ProcessMetrics[]) => {
      channel.onmessage(sample(processes));
      await settle();
    };
    const rows = () =>
      [...page.querySelectorAll('.table__body [role="row"]')].map((row) =>
        [...row.querySelectorAll('[role="gridcell"]')].map((cell) => plain(cell.textContent)),
      );
    const text = (id: string) => plain(page.querySelector(`[data-testid="${id}"]`)?.textContent);
    const search = async (query: string) => {
      const input = page.querySelector<HTMLInputElement>('[data-testid="process-search"]')!;
      input.value = query;
      input.dispatchEvent(new Event('input'));
      await settle();
    };
    const choose = async (name: string) => {
      const row = [...page.querySelectorAll<HTMLElement>('.table__body [role="row"]')].find((r) =>
        r.textContent?.includes(name),
      );
      row!.querySelector<HTMLElement>('[role="gridcell"]')!.click();
      await settle();
    };
    return { fixture, page, settle, send, rows, text, search, choose };
  }

  it('lists the processes by CPU, with an unknown CPU as «—» and never 0', async () => {
    const { page, send, rows, text } = await setup();
    expect(plain(page.querySelector('.table__empty')?.textContent)).toBe(
      'Esperando la primera lista de procesos',
    );

    await send(LIST);
    expect(text('processes-count')).toBe('5 procesos');
    expect(page.dataset['count']).toBe('5');
    expect(page.dataset['streamId']).toBe('7');
    expect(rows()).toEqual([
      ['chrome.exe', '5300', '12,3 %', '300,0 MB'],
      ['explorer.exe', '1200', '1,5 %', '120,0 MB'],
      ['System', '4', '0,1 %', '1,0 MB'],
      ['svchost.exe', '820', '0,0 %', '20,0 MB'],
      ['chrome.exe', '5310', '—', '80,0 MB'],
    ]);
  });

  it('searches by name or PID and sorts by any column', async () => {
    const { page, send, rows, text, search } = await setup();
    await send(LIST);

    await search('CHROME');
    expect(rows().map((row) => row[1])).toEqual(['5300', '5310']);
    expect(text('processes-count')).toBe('2 de 5 procesos');

    await search('12');
    expect(rows().map((row) => row[1])).toEqual(['1200']);

    await search('nada');
    expect(rows()).toEqual([]);
    expect(plain(page.querySelector('.table__empty')?.textContent)).toBe(
      'Ningún proceso coincide con «nada»',
    );

    await search('');
    page.querySelector<HTMLElement>('[data-sort="name"]')!.click();
    await send(LIST);
    expect(rows().map((row) => row[0])).toEqual([
      'chrome.exe',
      'chrome.exe',
      'explorer.exe',
      'svchost.exe',
      'System',
    ]);
  });

  it('shows the detail of the chosen process and keeps it while the list updates', async () => {
    details[1200] = {
      pid: 1200,
      name: 'explorer.exe',
      parentPid: 820,
      exePath: 'C:\\Windows\\explorer.exe',
      user: 'jose',
      startTimeMs: Date.UTC(2026, 11, 17, 12),
      partial: false,
    };
    const { page, send, text, choose } = await setup();
    await send(LIST);
    await choose('explorer.exe');

    expect(detailCalls).toEqual([1200]);
    expect(plain(page.querySelector('#process-detail-title')?.textContent)).toBe('explorer.exe');
    expect(text('detail-path')).toBe('C:\\Windows\\explorer.exe');
    expect(text('detail-user')).toBe('jose');
    expect(text('detail-cpu')).toBe('1,5 %');
    expect(text('detail-parent')).toBe('svchost.exe (820)');
    expect(page.querySelector('[data-testid="detail-partial"]')).toBeNull();

    // Una lista nueva actualiza el consumo sin volver a pedir el detalle.
    await send([proc(1200, 'explorer.exe', 3, 121), ...LIST.slice(2)]);
    expect(text('detail-cpu')).toBe('3,0 %');
    expect(detailCalls).toEqual([1200]);

    // El padre se puede abrir desde el detalle.
    details[820] = { ...details[1200], pid: 820, name: 'svchost.exe', parentPid: null };
    page.querySelector<HTMLElement>('[data-testid="detail-parent"] button')!.click();
    await send(LIST);
    expect(detailCalls).toEqual([1200, 820]);
    // «—» a la vista y el motivo para los lectores de pantalla.
    expect(text('detail-parent')).toBe('—El proceso que lo creó ya terminó');
  });

  it('marks a protected process as partial, without an error', async () => {
    details[4] = {
      pid: 4,
      name: 'System',
      parentPid: null,
      exePath: null,
      user: null,
      startTimeMs: null,
      partial: true,
    };
    const { page, send, text, choose } = await setup();
    await send(LIST);
    await choose('System');

    expect(text('detail-partial')).toContain('Parcial');
    expect(text('detail-path')).toBe('—Windows no da la ruta de este proceso sin permisos');
    expect(page.querySelector('[data-testid="detail-path"] [aria-hidden]')?.textContent).toBe('—');
    expect(page.querySelector('[data-testid="detail-error"]')).toBeNull();
  });

  it('says when the process ended, is gone or the detail failed', async () => {
    details[5300] = {
      pid: 5300,
      name: 'chrome.exe',
      parentPid: null,
      exePath: 'C:\\chrome.exe',
      user: 'jose',
      startTimeMs: 1,
      partial: false,
    };
    const { page, send, text, choose } = await setup();
    await send(LIST);
    await choose('5300');
    expect(page.querySelector('[data-testid="detail-ended"]')).toBeNull();

    await send(LIST.filter(({ pid }) => pid !== 5300));
    expect(text('detail-ended')).toBe('El proceso terminó.');
    expect(page.querySelector('[data-testid="detail-cpu"] [aria-hidden]')?.textContent).toBe('—');

    // Elegido justo cuando termina: el backend ya no lo encuentra.
    await send([...LIST, proc(9999, 'breve.exe', 1, 1)]);
    await choose('breve.exe');
    expect(text('detail-gone')).toBe('Este proceso ya no existe.');

    await send([...LIST, proc(666, 'roto.exe', 1, 1)]);
    await choose('roto.exe');
    expect(text('detail-error')).toContain('fallo del backend');

    page.querySelector<HTMLElement>('.detail__close')!.click();
    await send(LIST);
    expect(page.querySelector('[data-testid="process-detail"]')).toBeNull();
  });
});
