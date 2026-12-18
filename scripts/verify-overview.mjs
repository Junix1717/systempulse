// Verifica en la ventana real la vista general (tarea 3.5):
// - cada tarjeta muestra el valor del último snapshot del backend, con el mismo
//   formato (compara el DOM con `get_recent`, 5 veces, una por segundo);
// - los valores cambian solos y cada tarjeta dibuja su minigráfico;
// - los datos del equipo coinciden con `get_static_info`, y la temperatura dice
//   por qué falta;
// - en la ventana mínima (960 × 600) nada se desborda ni se recorta.
//
// Uso: node scripts/verify-overview.mjs <puerto> [--screenshots <carpeta>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;

const cdp = await connect(port);
await cdp.evaluate(`document.querySelector('.sidebar__link[href="/overview"]').click()`);

// Primero el DOM y después el backend: lo que muestra la pantalla ya está en el
// ring buffer cuando se pide `get_recent`. Al revés, un snapshot que llega
// durante la llamada deja el DOM más nuevo que lo leído (la carrera que hacía
// fallar 1 de cada 5 lecturas en la 3.9).
const readCards = () =>
  cdp.evaluate(`(async () => {
    const cards = Object.fromEntries(['cpu', 'memory', 'disk', 'network'].map((id) => {
      const card = document.querySelector('[data-testid="card-' + id + '"]');
      return [id, {
        value: card.querySelector('.sp-value').textContent.replaceAll('\\u00a0', ' ').trim(),
        lines: card.querySelectorAll('polyline').length,
      }];
    }));
    const recent = await window.__TAURI_INTERNALS__.invoke('get_recent');
    return { cards, recent: recent.slice(-3) };
  })()`);

const number = (value) =>
  new Intl.NumberFormat('es', { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(value);
const sum = (values) => values.filter((v) => v !== null).reduce((a, b) => a + b, 0);

/** Formato independiente del de la app, para no validar el código con él mismo. */
function scaled(value, base, units, wholeFirst) {
  let unit = 0;
  while (
    unit < units.length - 1 &&
    Number(value.toFixed(unit === 0 && wholeFirst ? 0 : 1)) >= base
  ) {
    value /= base;
    unit++;
  }
  return `${unit === 0 && wholeFirst ? Math.round(value) : number(value)} ${units[unit]}`;
}

function expected({ cpu, memory, disks, networks }) {
  const disk = sum(disks.flatMap((d) => [d.readBps, d.writeBps]));
  const network = sum(networks.flatMap((n) => [n.rxBps, n.txBps]));
  return {
    cpu: `${number(cpu.totalPct)} %`,
    memory: `${number((memory.usedBytes / memory.totalBytes) * 100)} %`,
    disk: scaled(disk, 1024, ['B/s', 'KB/s', 'MB/s', 'GB/s'], true),
    network: networks.length
      ? scaled((network * 8) / 1000, 1000, ['Kbps', 'Mbps', 'Gbps'], false)
      : '—Sin red activa',
  };
}

await sleep(3000);
const samples = [];
for (let i = 0; i < 5; i++) {
  const { cards, recent } = await readCards();
  // El DOM puede ir un snapshot por detrás (el repintado aún no ocurrió) y
  // pueden llegar más mientras se pide `get_recent`: vale cualquiera de las tres
  // últimas, pero las cuatro tarjetas deben salir de la misma.
  const matches = recent.some((snapshot) => {
    const want = expected(snapshot);
    return Object.keys(want).every((id) => cards[id].value === want[id]);
  });
  samples.push({ cards, matches, ...(matches ? {} : { expected: recent.map(expected) }) });
  await sleep(1000);
}

const info = await cdp.evaluate(`window.__TAURI_INTERNALS__.invoke('get_static_info')`);
const facts = await cdp.evaluate(`document.querySelector('sp-overview-page dl').textContent`);
const temperature = await cdp.evaluate(
  `Boolean(document.querySelector('sp-overview-page dl [title="No disponible sin driver"]'))`,
);

/** Elementos que se salen de su caja: texto recortado o scroll horizontal. */
const overflow = () =>
  cdp.evaluate(`[...document.querySelectorAll('.content, .card__secondary, .sp-value, dd')]
    .filter((el) => el.scrollWidth > el.clientWidth + 1)
    .map((el) => el.className + ': ' + el.textContent.trim().slice(0, 60))`);

const screenshot = async (name) => {
  if (!shotsDir) return;
  mkdirSync(shotsDir, { recursive: true });
  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(shotsDir, `${name}.png`), Buffer.from(shot.result.data, 'base64'));
};

const layout = { current: await overflow() };
await screenshot('overview');
await cdp.send('Emulation.setDeviceMetricsOverride', {
  width: 960,
  height: 600,
  deviceScaleFactor: 1,
  mobile: false,
});
await sleep(500);
layout.minimum = await overflow();
await screenshot('overview-minimum');
await cdp.send('Emulation.clearDeviceMetricsOverride');

const checks = {
  valuesMatchBackend: samples.every((s) => s.matches),
  valuesChange: new Set(samples.map((s) => JSON.stringify(s.cards))).size > 1,
  everyCardHasHistory: samples.every((s) => Object.values(s.cards).every((c) => c.lines > 0)),
  machineFacts: [info.cpuModel, info.osVersion, info.hostname].every((v) => facts.includes(v)),
  temperatureExplained: temperature,
  nothingOverflows: layout.current.length === 0 && layout.minimum.length === 0,
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const ok = Object.values(checks).every(Boolean);
// El nombre del equipo no se imprime: la salida puede acabar en un informe.
console.log(
  JSON.stringify({ samples, layout, consoleErrors: cdp.consoleErrors, checks, ok }, null, 2),
);
cdp.close();
process.exit(ok ? 0 : 1);
