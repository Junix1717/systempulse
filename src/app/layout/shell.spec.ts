import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { routes } from '../app.routes';
import { DEFAULT_SETTINGS } from '../core/stores/settings.store';
import { TEST_STATIC_INFO } from '../core/tauri/testing';
import { SECTIONS } from './sections';

describe('Shell', () => {
  const originalMatchMedia = window.matchMedia;
  let subscriptions = 0;

  // La primera importación de las vistas diferidas cuesta segundos (Vitest
  // compila cada chunk con sus componentes) y se la llevaba la primera prueba
  // que navegaba: «Ctrl+1…7» tardaba 4,6 s de un límite de 5 y fallaba con el
  // equipo cargado. Se importan aquí una vez, con margen propio, y así el
  // tiempo de cada prueba mide solo lo que prueba.
  beforeAll(async () => {
    const views = routes.flatMap((route) => route.children ?? []);
    await Promise.all(views.map((view) => view.loadComponent?.()));
  }, 30_000);

  async function setup(url = '/', narrow = false) {
    subscriptions = 0;
    // jsdom no tiene `matchMedia`: se simula el ancho de la ventana.
    window.matchMedia = (() => ({
      matches: narrow,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    })) as unknown as typeof window.matchMedia;
    // El shell abre la telemetría al arrancar: se simula solo en la prueba.
    mockIPC((cmd) => {
      if (cmd === 'get_static_info') return TEST_STATIC_INFO;
      if (cmd === 'subscribe') return ++subscriptions;
      if (cmd === 'get_recent') return [];
      if (cmd === 'get_settings') return DEFAULT_SETTINGS;
      if (cmd === 'get_history') throw new Error('sin historial en esta prueba');
      return null;
    });
    TestBed.configureTestingModule({ providers: [provideRouter(routes)] });
    const harness = await RouterTestingHarness.create(url);
    const shell = harness.fixture.nativeElement as HTMLElement;
    return { harness, shell, router: TestBed.inject(Router) };
  }

  afterEach(() => {
    clearMocks();
    window.matchMedia = originalMatchMedia;
  });

  it('lists the 11 sections and opens the overview by default', async () => {
    const { shell, router } = await setup();
    expect(SECTIONS.length).toBe(11);
    expect(shell.querySelectorAll('.sidebar__link').length).toBe(11);
    expect(router.url).toBe('/overview');
    expect(shell.querySelector('[data-testid="nav-overview"]')?.getAttribute('aria-current')).toBe(
      'page',
    );
  });

  it('marks the sections outside the MVP as coming soon, and they still open', async () => {
    const { shell } = await setup('/gpu');
    const gpu = shell.querySelector('[data-testid="nav-gpu"]');
    expect(gpu?.classList).toContain('sidebar__link--soon');
    expect(gpu?.textContent).toContain('Próximamente · v0.3');
    expect(shell.querySelector('sp-coming-soon-page')?.textContent).toContain('v0.3');
    expect(shell.querySelectorAll('.sidebar__link--soon').length).toBe(3);
  });

  it('Ctrl+1…8 open the MVP sections', async () => {
    const { harness, router } = await setup();
    const press = async (key: string, ctrlKey = true) => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key, ctrlKey, bubbles: true }));
      await harness.fixture.whenStable();
    };

    await press('2');
    expect(router.url).toBe('/cpu');
    await press('7');
    expect(router.url).toBe('/settings');
    await press('6');
    expect(router.url).toBe('/processes');
    // Sin Ctrl, o con una tecla sin sección, no pasa nada.
    await press('3', false);
    await press('9');
    expect(router.url).toBe('/processes');
    await press('8');
    expect(router.url).toBe('/history');
  });

  it('keeps one telemetry subscription when coming back to a view', async () => {
    const { harness } = await setup();
    await harness.navigateByUrl('/cpu');
    await harness.navigateByUrl('/overview');
    expect(subscriptions).toBe(1);
  });

  it('collapses to icons with its button, keeping every link labelled', async () => {
    const { harness, shell } = await setup();
    const toggle = shell.querySelector<HTMLButtonElement>('[data-testid="sidebar-toggle"]');
    expect(toggle?.getAttribute('aria-expanded')).toBe('true');

    toggle?.click();
    await harness.fixture.whenStable();
    expect(toggle?.getAttribute('aria-expanded')).toBe('false');
    expect(shell.querySelector('.sidebar__label')).toBeNull();
    expect(shell.querySelector('[data-testid="nav-cpu"]')?.getAttribute('aria-label')).toBe(
      'CPU · Ctrl+2',
    );
  });

  it('starts collapsed in a narrow window', async () => {
    const { shell } = await setup('/', true);
    expect(shell.querySelector('.sidebar--collapsed')).not.toBeNull();
  });
});
