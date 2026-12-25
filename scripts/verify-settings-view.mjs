// Verifica en la app real la vista Configuración (tarea 3.9, PHASE3 §11: «El
// intervalo, el tema y las unidades se aplican sin reiniciar y sobreviven a un
// reinicio de la app»). Arranca la app ella misma, porque tiene que reiniciarla:
//
// 1. Abre Configuración desde la barra lateral y comprueba que marca los
//    valores guardados.
// 2. Pulsa, como un usuario, tema oscuro, unidades decimales, red en bytes/s
//    e intervalo de 2 s. Cada cambio se guarda en settings.json y se ve al
//    momento: `data-theme` en <html>, la tarjeta de memoria de la Vista
//    general en GB decimales, la de red en B/s, los minigráficos con 30
//    muestras (60 s a 2 s) y las muestras cada ~2 s, con el mismo stream.
// 3. Tras reiniciar, la app arranca con todo eso aplicado.
//
// Usa una carpeta de datos temporal (SYSTEMPULSE_DATA_DIR): nunca toca los ajustes
// del usuario. Se niega a empezar si ya hay una instancia de la app abierta.
//
// Uso: node scripts/verify-settings-view.mjs <exe> <puerto>
//   (por ejemplo, target\debug\systempulse.exe 9333)
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const exe = resolve(process.argv[2] ?? 'target/debug/systempulse.exe');
const port = process.argv[3] ?? '9333';
const dataDir = mkdtempSync(join(tmpdir(), 'systempulse-verify-settings-view-'));
const settingsFile = join(dataDir, 'settings.json');

const powershell = async (script) =>
  (
    await promisify(execFile)(
      'powershell',
      ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
      { windowsHide: true },
    )
  ).stdout.trim();

const running = async () =>
  Number(await powershell('@(Get-Process -Name systempulse -ErrorAction SilentlyContinue).Count'));

async function launch() {
  const child = spawn(exe, [], {
    env: {
      ...process.env,
      SYSTEMPULSE_DATA_DIR: dataDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: 'ignore',
  });
  const exited = new Promise((resolve) => child.once('exit', resolve));
  const cdp = await connect(port, { timeoutSeconds: 60 });
  // Con dos muestras ya hay velocidades y dos puntos en los minigráficos.
  for (let i = 0; i < 60; i++) {
    const samples = await cdp.evaluate(
      `Number(document.querySelector('sp-shell')?.dataset.samples ?? 0)`,
    );
    if (samples >= 2) break;
    await sleep(250);
  }
  return { child, exited, cdp };
}

async function close(app) {
  await app.cdp.close();
  await powershell(`(Get-Process -Id ${app.child.pid}).CloseMainWindow() | Out-Null`);
  const code = await Promise.race([app.exited, sleep(15000).then(() => 'timeout')]);
  if (code === 'timeout') app.child.kill();
  await sleep(2000);
  return code !== 'timeout';
}

const invoke = (cdp, cmd, args = {}) =>
  cdp.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})
    .then((value) => ({ value }), (error) => ({ error: String(error) }))`);

/** Navega con la barra lateral, como un usuario, y espera a la vista. */
async function open(cdp, path, selector) {
  await cdp.evaluate(`document.querySelector('a[href="/${path}"]').click()`);
  for (let i = 0; i < 40; i++) {
    if (await cdp.evaluate(`!!document.querySelector(${JSON.stringify(selector)})`)) return true;
    await sleep(100);
  }
  return false;
}

/** Pulsa una opción de Configuración y espera a que termine de guardarse. */
async function pick(cdp, id) {
  await cdp.evaluate(`document.querySelector('[data-testid="${id}"]').click()`);
  for (let i = 0; i < 50; i++) {
    const status = await cdp.evaluate(
      `document.querySelector('[data-testid="settings-status"]')?.textContent ?? ''`,
    );
    if (status.includes('sin reiniciar')) return true;
    await sleep(100);
  }
  return false;
}

const checked = (cdp, ids) =>
  cdp.evaluate(
    `${JSON.stringify(ids)}.every((id) => document.querySelector('[data-testid="' + id + '"]')?.checked)`,
  );

const plain = (text) => text.replaceAll('\u00a0', ' ').replace(/\s+/g, ' ').trim();
const cardText = async (cdp, resource) =>
  plain(
    await cdp.evaluate(
      `document.querySelector('[data-testid="card-${resource}"]')?.textContent ?? ''`,
    ),
  );
/**
 * Muestras que caben a lo ancho de un minigráfico: el ancho entre la
 * separación de dos puntos seguidos (con 2 muestras ya se puede medir).
 */
const sparklineCapacity = (cdp, resource) =>
  cdp.evaluate(`(() => {
    const svg = document.querySelector('[data-testid="card-${resource}"] svg');
    const width = Number(svg.getAttribute('viewBox').split(' ')[2]);
    const xs = [...svg.querySelectorAll('polyline')]
      .flatMap((line) => line.getAttribute('points').trim().split(/\\s+/))
      .map((point) => Number(point.split(',')[0]));
    // Una muestra suelta se dibuja con su punto repetido: separación 0.
    const step = xs.slice(1).map((x, i) => x - xs[i]).find((d) => d > 0);
    return step ? Math.round(width / step) + 1 : null;
  })()`);

/** El total de memoria como lo rotula la Vista general, con un decimal. */
const gb = (bytes, base) =>
  `${(bytes / base ** 3).toLocaleString('es', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;

async function recentGaps(cdp, n) {
  const { value } = await invoke(cdp, 'get_recent');
  const ts = value.slice(-n - 1).map((snapshot) => snapshot.tsMs);
  return ts.slice(1).map((t, i) => t - ts[i]);
}
const near = (gaps, ms) => gaps.length > 0 && gaps.every((gap) => Math.abs(gap - ms) <= ms * 0.2);

if ((await running()) > 0) {
  console.error('Hay una instancia de systempulse abierta: ciérrala antes de ejecutar el script.');
  process.exit(2);
}
const checks = {};
const details = {};
let app;
try {
  // La carpeta está vacía: se parte de los valores por defecto.
  app = await launch();
  const { cdp } = app;
  const total = (await invoke(cdp, 'get_recent')).value.at(-1).memory.totalBytes;
  details.totalBinary = gb(total, 1024);
  details.totalDecimal = gb(total, 1000);

  // Antes: binarias y bits.
  checks.overviewBinaryBefore = (await cardText(cdp, 'memory')).includes(
    `de ${details.totalBinary}`,
  );
  checks.overviewBitsBefore = /bps/.test(await cardText(cdp, 'network'));
  details.sparklineBefore = await sparklineCapacity(cdp, 'cpu');
  checks.sparkline60Before = details.sparklineBefore === 60;

  // 1. La vista marca los valores guardados.
  checks.settingsOpened = await open(cdp, 'settings', '[data-testid="interval-1000"]');
  checks.defaultsMarked = await checked(cdp, [
    'interval-1000',
    'theme-system',
    'bytes-binary',
    'network-bits',
  ]);

  // 2. Cada cambio se guarda y se aplica al momento.
  const streamBefore = await cdp.evaluate(`document.querySelector('sp-shell').dataset.streamId`);
  checks.themeSaved = await pick(cdp, 'theme-dark');
  checks.themeApplied = (await cdp.evaluate(`document.documentElement.dataset.theme`)) === 'dark';
  checks.bytesSaved = await pick(cdp, 'bytes-decimal');
  checks.networkSaved = await pick(cdp, 'network-bytes');
  checks.intervalSaved = await pick(cdp, 'interval-2000');
  details.file = JSON.parse(readFileSync(settingsFile, 'utf8'));
  checks.fileHasAll =
    JSON.stringify(details.file) ===
    JSON.stringify({
      sampleIntervalMs: 2000,
      theme: 'dark',
      byteUnits: 'decimal',
      networkUnits: 'bytes',
      storeIntervalMs: 5000,
      rawRetentionHours: 48,
      minuteRetentionDays: 30,
      hourRetentionDays: 365,
    });
  checks.historyNote = (
    await cdp.evaluate(`document.querySelector('[data-testid="interval-note"]').textContent`)
  ).includes('10 min');

  await open(cdp, 'overview', '[data-testid="card-memory"]');
  await sleep(9000);
  details.memoryCard = await cardText(cdp, 'memory');
  checks.overviewDecimal = details.memoryCard.includes(`de ${details.totalDecimal}`);
  details.networkCard = await cardText(cdp, 'network');
  checks.overviewBytes = /B\/s/.test(details.networkCard) && !/bps/.test(details.networkCard);
  details.sparklineAfter = await sparklineCapacity(cdp, 'cpu');
  checks.sparkline30After = details.sparklineAfter === 30;
  details.hotGaps = await recentGaps(cdp, 3);
  checks.intervalApplied = near(details.hotGaps, 2000);
  checks.sameStream =
    (await cdp.evaluate(`document.querySelector('sp-shell').dataset.streamId`)) === streamBefore;
  checks.noConsoleErrors1 = cdp.consoleErrors.length === 0;
  checks.closedInOrder1 = await close(app);
  app = null;

  // 3. Todo sobrevive al reinicio.
  app = await launch();
  await sleep(3000);
  checks.themeAfterRestart =
    (await app.cdp.evaluate(`document.documentElement.dataset.theme`)) === 'dark';
  checks.decimalAfterRestart = (await cardText(app.cdp, 'memory')).includes(
    `de ${details.totalDecimal}`,
  );
  checks.settingsAfterRestart =
    (await open(app.cdp, 'settings', '[data-testid="interval-2000"]')) &&
    (await checked(app.cdp, ['interval-2000', 'theme-dark', 'bytes-decimal', 'network-bytes']));
  checks.noConsoleErrors2 = app.cdp.consoleErrors.length === 0;
  checks.closedInOrder2 = await close(app);
  app = null;
} finally {
  if (app) {
    await app.cdp.close();
    app.child.kill();
    await sleep(2000);
  }
  rmSync(dataDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
}

const result = { details, checks, ok: Object.values(checks).every(Boolean) };
console.log(JSON.stringify(result, null, 2));
process.exit(result.ok ? 0 : 1);
