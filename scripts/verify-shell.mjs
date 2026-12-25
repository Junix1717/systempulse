// Verifica en la ventana real el marco de la app (tarea 3.2).
//
// - Las 11 secciones están en la barra lateral y cada una abre su vista.
// - Las 3 que no están en el MVP se marcan «Próximamente».
// - Ctrl+1…8 navega, con eventos de teclado reales (Input.dispatchKeyEvent):
//   así se comprueba que WebView2 no se queda los atajos.
// - Con la ventana mínima (960 × 600, emulada) la barra se pliega sola y el
//   contenido no se desborda en horizontal.
// - Sin peticiones fuera de la app ni errores de consola.
// - Con --screenshots <carpeta>, guarda capturas (ancha y estrecha).
//
// Uso: node scripts/verify-shell.mjs <puerto> [--screenshots <carpeta>]
// Vale para `tauri dev` y para el build embebido. Ver docs/TESTING.md.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;

const cdp = await connect(port);
const origin = await cdp.evaluate('location.origin');
await cdp.evaluate(`location.assign('${origin}/')`);
await sleep(1500);

const path = () => cdp.evaluate('location.pathname');
const shot = async (name) => {
  if (!shotsDir) return;
  mkdirSync(shotsDir, { recursive: true });
  const res = await cdp.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(shotsDir, `shell-${name}.png`), Buffer.from(res.result.data, 'base64'));
};

// 1. Secciones de la barra lateral.
const nav = JSON.parse(
  await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('.sidebar__link')].map((a) => ({
    path: a.getAttribute('href'),
    soon: a.classList.contains('sidebar__link--soon'),
  })))`),
);

// 2. Cada sección abre su vista (clic real en el enlace).
const visits = [];
for (const { path: href } of nav) {
  await cdp.evaluate(`document.querySelector('.sidebar__link[href="${href}"]').click()`);
  await sleep(300);
  const state = JSON.parse(
    await cdp.evaluate(`JSON.stringify({
      path: location.pathname,
      current: document.querySelector('[aria-current="page"]')?.getAttribute('href') ?? null,
      heading: document.querySelector('.content h1')?.textContent?.trim() ?? null,
    })`),
  );
  visits.push({
    href,
    ...state,
    ok: state.path === href && state.current === href && !!state.heading,
  });
}
await cdp.evaluate(`document.querySelector('.sidebar__link[href="/overview"]').click()`);
await sleep(300);
await shot('wide');

// 3. Atajos con teclado real.
const press = async (digit) => {
  const base = {
    modifiers: 2,
    key: digit,
    code: `Digit${digit}`,
    windowsVirtualKeyCode: 48 + Number(digit),
  };
  await cdp.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...base });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
  await sleep(300);
  return path();
};
const expected = {
  1: '/overview',
  2: '/cpu',
  3: '/memory',
  4: '/storage',
  5: '/network',
  6: '/processes',
  7: '/settings',
  8: '/history',
};
const shortcuts = {};
for (const digit of ['2', '3', '4', '5', '6', '7', '8', '1'])
  shortcuts[`Ctrl+${digit}`] = await press(digit);

// 4. Ventana mínima: la barra se pliega sola y nada se desborda.
await cdp.send('Emulation.setDeviceMetricsOverride', {
  width: 960,
  height: 600,
  deviceScaleFactor: 1,
  mobile: false,
});
await sleep(400);
const narrow = JSON.parse(
  await cdp.evaluate(`JSON.stringify({
    collapsed: !!document.querySelector('.sidebar--collapsed'),
    sidebarWidth: document.querySelector('.sidebar').getBoundingClientRect().width,
    horizontalOverflow: document.documentElement.scrollWidth > window.innerWidth,
  })`),
);
await shot('narrow');
await cdp.send('Emulation.clearDeviceMetricsOverride');
await sleep(300);

const external = await cdp.evaluate(`performance.getEntriesByType('resource')
  .map((e) => e.name)
  .filter((url) => !url.startsWith(location.origin) && !url.startsWith('ipc:') && !url.startsWith('http://ipc.localhost'))`);

const checks = {
  elevenSections: nav.length === 11,
  threeComingSoon: nav.filter((n) => n.soon).length === 3,
  everySectionOpens: visits.every((v) => v.ok),
  shortcutsNavigate: Object.entries(expected).every(([d, p]) => shortcuts[`Ctrl+${d}`] === p),
  collapsesInMinimumWindow:
    narrow.collapsed && narrow.sidebarWidth < 80 && !narrow.horizontalOverflow,
  noExternalRequests: external.length === 0,
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const ok = Object.values(checks).every(Boolean);
console.log(
  JSON.stringify(
    { visits, shortcuts, narrow, external, consoleErrors: cdp.consoleErrors, checks, ok },
    null,
    2,
  ),
);
cdp.close();
process.exit(ok ? 0 : 1);
