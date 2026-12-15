// Verifica en la ventana real la página de muestra del sistema de diseño
// (tareas 3.1 y 3.4). La página no existe en producción: usar `npm run tauri dev`
// o, para probarla con la CSP, un build embebido con la configuración de
// desarrollo de Angular (ver docs/TESTING.md).
//
// - Abre /dev/styleguide y cambia el tema con sus botones (claro, oscuro, sistema).
// - Comprueba que `data-theme` y los tokens (`--sp-bg`, `--sp-text`) cambian, y
//   que la barra de título nativa sigue el tema (consulta el tema de la ventana).
// - Comprueba que la página no pidió nada fuera de la app (fuentes, iconos...).
// - Comprueba que ECharts dibuja en su canvas y que la tabla de 500 filas solo
//   crea las visibles, también después de desplazarse hasta el final.
// - Con --screenshots <carpeta>, guarda una captura PNG de cada tema.
//
// Uso: node scripts/verify-styleguide.mjs <puerto> [--screenshots <carpeta>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;

const cdp = await connect(port);
const origin = await cdp.evaluate('location.origin');
await cdp.evaluate(`location.assign('${origin}/dev/styleguide')`);

let ready = false;
for (let i = 0; i < 40 && !ready; i++) {
  await sleep(250);
  ready = await cdp.evaluate(`Boolean(document.querySelector('[data-testid="theme-dark"]'))`);
}
if (!ready) {
  console.log(
    JSON.stringify({ ok: false, error: 'la página de muestra no cargó (¿build de producción?)' }),
  );
  process.exit(1);
}

const state = () =>
  cdp.evaluate(`(async () => {
    const style = getComputedStyle(document.documentElement);
    return {
      dataTheme: document.documentElement.dataset.theme ?? null,
      bg: style.getPropertyValue('--sp-bg').trim(),
      text: style.getPropertyValue('--sp-text').trim(),
      bodyBackground: getComputedStyle(document.body).backgroundColor,
      windowTheme: await window.__TAURI_INTERNALS__.invoke('plugin:window|theme', { label: 'main' }),
    };
  })()`);

const results = {};
for (const mode of ['light', 'dark', 'system']) {
  await cdp.evaluate(`document.querySelector('[data-testid="theme-${mode}"]').click()`);
  await sleep(400);
  results[mode] = await state();
  if (shotsDir && mode !== 'system') {
    mkdirSync(shotsDir, { recursive: true });
    const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
    const file = join(shotsDir, `styleguide-${mode}.png`);
    writeFileSync(file, Buffer.from(shot.result.data, 'base64'));
    results[mode].screenshot = file;
  }
}

// El canvas tiene píxeles pintados en cada gráfico.
const charts = await cdp.evaluate(`[...document.querySelectorAll('sp-chart canvas')].map((c) =>
  c.getContext('2d').getImageData(0, 0, c.width, c.height).data.some((v) => v !== 0))`);

const tableRows = () =>
  cdp.evaluate(`(() => {
    const rows = [...document.querySelectorAll('sp-data-table [data-index]')];
    return { rendered: rows.length, last: Number(rows.at(-1)?.dataset.index ?? -1) };
  })()`);
const table = { start: await tableRows() };
await cdp.evaluate(
  `document.querySelector('sp-data-table cdk-virtual-scroll-viewport').scrollTop = 1e6`,
);
await sleep(400);
table.end = await tableRows();

// Todo lo que cargó la página debe venir de la propia app.
const external = await cdp.evaluate(`performance.getEntriesByType('resource')
  .map((e) => e.name)
  .filter((url) => !url.startsWith(location.origin) && !url.startsWith('ipc:') && !url.startsWith('http://ipc.localhost'))`);

const checks = {
  lightApplied: results.light.dataTheme === 'light' && results.light.windowTheme === 'light',
  darkApplied: results.dark.dataTheme === 'dark' && results.dark.windowTheme === 'dark',
  tokensChange: results.light.bg !== results.dark.bg && results.light.text !== results.dark.text,
  systemFollowsWindows: results.system.dataTheme === results.system.windowTheme,
  chartsPainted: charts.length > 0 && charts.every(Boolean),
  tableVirtualized:
    table.start.rendered > 0 &&
    table.start.rendered < 60 &&
    table.end.rendered < 60 &&
    table.end.last === 499,
  noExternalRequests: external.length === 0,
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const ok = Object.values(checks).every(Boolean);

// Deja la ventana como estaba: en la página principal.
await cdp.evaluate(`location.assign('${origin}/')`);
console.log(
  JSON.stringify(
    { results, charts, table, external, consoleErrors: cdp.consoleErrors, checks, ok },
    null,
    2,
  ),
);
cdp.close();
process.exit(ok ? 0 : 1);
