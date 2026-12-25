// Verifica en la app real los ajustes del historial (tarea 4.7, PHASE4 §8), pulsados
// en Configuración como lo haría una persona y comprobados con SQL aparte:
//
// 1. El tamaño que se ve es el de la base más su WAL.
// 2. Reducir la retención pide confirmación. Al cancelar no cambia nada; al
//    confirmar se borra en segundos lo que sobra de ese nivel, y solo de ese.
// 3. El intervalo cambia sin reiniciar: 1 s y después 15 s, sin perder ventanas.
// 4. Tras reiniciar, todo sigue elegido y el gráfico de 1 h usa el paso nuevo.
//
// Arranca la app ella misma con una carpeta de datos temporal (SYSTEMPULSE_DATA_DIR)
// y una base sintética: nunca toca ni el historial ni los ajustes del usuario.
//
// Tarda alrededor de un minuto.
// Uso: node scripts/verify-storage-settings.mjs <exe> <puerto> [--screenshot <png>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile, spawn } from 'node:child_process';
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';
import { fillHistory } from './history-fixture.mjs';

const exe = resolve(process.argv[2] ?? 'target/release/systempulse.exe');
const port = process.argv[3] ?? '9333';
const shotArg = process.argv.indexOf('--screenshot');
const shotFile = shotArg > 0 ? process.argv[shotArg + 1] : null;
const HOUR = 3_600_000;
const DAY = 24 * HOUR;

const powershell = async (script) =>
  (
    await promisify(execFile)(
      'powershell',
      ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
      { windowsHide: true },
    )
  ).stdout.trim();

if (Number(await powershell('@(Get-Process systempulse -ErrorAction SilentlyContinue).Count'))) {
  console.error('Hay una instancia de systempulse abierta: ciérrala antes de ejecutar el script.');
  process.exit(2);
}

const dataDir = mkdtempSync(join(tmpdir(), 'systempulse-verify-storage-'));
const database = join(dataDir, 'systempulse.db');
const settingsFile = join(dataDir, 'settings.json');
const launched = [];

async function launch() {
  const child = spawn(exe, [], {
    env: {
      ...process.env,
      SYSTEMPULSE_DATA_DIR: dataDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: 'ignore',
  });
  child.exited = new Promise((done) => child.once('exit', done));
  launched.push(child);
  return { child, cdp: await connect(port, { timeoutSeconds: 60 }) };
}
async function closeApp({ child, cdp }) {
  cdp.close();
  await powershell(`(Get-Process -Id ${child.pid}).CloseMainWindow() | Out-Null`);
  const closed = await Promise.race([child.exited.then(() => true), sleep(15000)]);
  await sleep(1500); // los procesos de WebView2 y el puerto
  return closed === true;
}

/** Espera a que `test` devuelva algo cierto. */
async function until(test, seconds) {
  for (let i = 0; i < seconds * 5; i++) {
    const value = await test();
    if (value) return value;
    await sleep(200);
  }
  return null;
}

/** Filas y primera hora de cada nivel. */
function levels() {
  const db = new DatabaseSync(database, { readOnly: true });
  try {
    const read = (level) =>
      db.prepare(`SELECT count(*) AS rows, min(ts) AS first FROM system_${level}`).get();
    return { raw: read('raw'), minute: read('1m'), hour: read('1h') };
  } finally {
    db.close();
  }
}
const bytesOnDisk = () =>
  [database, `${database}-wal`].reduce(
    (sum, file) => sum + (existsSync(file) ? statSync(file).size : 0),
    0,
  );
const megabytes = (bytes) => bytes / 1024 ** 2;
const saved = () => (existsSync(settingsFile) ? JSON.parse(readFileSync(settingsFile)) : null);

const checks = {};
const details = {};
let app;
try {
  // La app crea la base; después se llena y se vuelve a abrir.
  app = await launch();
  await until(() => existsSync(database), 20);
  await sleep(2000);
  await closeApp(app);
  fillHistory(database, Date.now());

  app = await launch();
  let { cdp } = app;
  const text = (id) =>
    cdp.evaluate(`document.querySelector('[data-testid="${id}"]')?.textContent.trim() ?? null`);
  const click = (id) => cdp.evaluate(`document.querySelector('[data-testid="${id}"]').click()`);
  const checked = (id) =>
    cdp.evaluate(`document.querySelector('[data-testid="${id}"]')?.checked ?? null`);
  const openSettings = async () => {
    await until(() => cdp.evaluate(`!!document.querySelector('a[href="/settings"]')`), 20);
    await cdp.evaluate(`document.querySelector('a[href="/settings"]').click()`);
    return until(() => checked('raw-retention-48').then((value) => value !== null), 10);
  };
  await openSettings();

  // 1. Tamaño.
  const sizeMatches = async () => {
    const shown = (await text('history-size'))?.replaceAll('\u00a0', ' ') ?? '';
    const value = Number(shown.replace(/[^\d,]/g, '').replace(',', '.'));
    details.size = { shown, mb: megabytes(bytesOnDisk()) };
    return shown.endsWith('MB') && Math.abs(value - details.size.mb) <= 0.1;
  };
  checks.sizeMatches = (await until(sizeMatches, 15)) === true;
  await sleep(1500); // la retención del arranque
  const before = levels();
  details.sizeBefore = megabytes(bytesOnDisk());

  // 2. Cancelar no cambia nada; confirmar borra solo ese nivel.
  await click('raw-retention-24');
  checks.warns = /más de 24 horas/.test((await text('retention-warning')) ?? '');
  checks.focusOnCancel =
    (await cdp.evaluate(`document.activeElement?.dataset.testid`)) === 'retention-cancel';
  if (shotFile) {
    const res = await cdp.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(shotFile, Buffer.from(res.result.data, 'base64'));
  }
  await click('retention-cancel');
  await sleep(2500);
  checks.cancelRestoresChoice = (await checked('raw-retention-48')) === true;
  checks.cancelSavesNothing = saved() === null && levels().raw.first === before.raw.first;

  await click('raw-retention-24');
  await click('retention-confirm');
  const start = Date.now();
  checks.rawShortened = !!(await until(() => levels().raw.first > Date.now() - DAY - HOUR, 10));
  details.rawShortenedMs = Date.now() - start;
  let now = levels();
  checks.rawKeepsADay = now.raw.first <= Date.now() - DAY;
  checks.otherLevelsKept =
    now.minute.first === before.minute.first && now.hour.first === before.hour.first;

  await click('minute-retention-7');
  await click('retention-confirm');
  checks.minuteShortened = !!(await until(
    () => levels().minute.first > Date.now() - 7 * DAY - 2 * HOUR,
    10,
  ));
  now = levels();
  checks.minuteKeepsAWeek = now.minute.first <= Date.now() - 7 * DAY;
  checks.hoursKept = now.hour.first === before.hour.first;
  details.levels = { before, after: now };

  // 3. El intervalo, en caliente.
  await click('store-interval-1000');
  await sleep(8000);
  const switched = Date.now();
  await click('store-interval-15000');
  await sleep(33000);
  details.sizeAfter = megabytes(bytesOnDisk());
  checks.sizeStillMatches = (await until(sizeMatches, 15)) === true;
  const wanted = {
    storeIntervalMs: 15000,
    rawRetentionHours: 24,
    minuteRetentionDays: 7,
    hourRetentionDays: 365,
  };
  const file = saved();
  details.file = file;
  checks.fileSaved = Object.entries(wanted).every(([key, value]) => file?.[key] === value);
  checks.noConsoleErrors = cdp.consoleErrors.length === 0;
  checks.closedInOrder = await closeApp(app);
  app = null;
  details.sizeClosed = megabytes(bytesOnDisk());

  const db = new DatabaseSync(database, { readOnly: true });
  const rows = db
    .prepare('SELECT ts, n FROM system_raw WHERE ts >= ? ORDER BY ts')
    .all(switched - 7000);
  db.close();
  details.windows = rows.map(({ ts, n }) => `${(ts - rows[0].ts) / 1000}s:${n}`).join(' ');
  const one = rows.filter(({ ts, n }) => ts < switched - 1000 && n <= 2).length;
  const fifteen = rows.filter(({ ts, n }) => ts % 15000 === 0 && n >= 13).length;
  checks.oneSecondWindows = one >= 5;
  checks.fifteenSecondWindows = fifteen >= 1;
  // Cada ventana dura hasta la siguiente: la suma de muestras es el tiempo pasado.
  const samples = rows.slice(0, -1).reduce((sum, { n }) => sum + n, 0);
  const elapsed = (rows.at(-1).ts - rows[0].ts) / 1000;
  details.samples = { samples, elapsed };
  checks.noSamplesLost = Math.abs(samples - elapsed) <= 1;

  // 4. Tras reiniciar, ya en otra ventana: reabrir en la misma la repetiría.
  await sleep(15000 - (Date.now() % 15000));
  app = await launch();
  ({ cdp } = app);
  await openSettings();
  checks.keptAfterRestart =
    (await checked('store-interval-15000')) &&
    (await checked('raw-retention-24')) &&
    (await checked('minute-retention-7')) &&
    (await checked('hour-retention-365'));
  const hour = await cdp.evaluate(
    `window.__TAURI_INTERNALS__.invoke('get_history', { range: 'hour', disk: null, network: null })
      .then(({ stepMs, cpu }) => ({ stepMs, known: cpu.avg.filter((v) => v !== null).length }))`,
  );
  details.hour = hour;
  checks.chartUsesTheNewStep = hour.stepMs === 15000 && hour.known > 100;
  checks.closedInOrder2 = await closeApp(app);
  app = null;

  const log = readdirSync(join(dataDir, 'logs'))
    .map((name) => readFileSync(join(dataDir, 'logs', name), 'utf8'))
    .join('\n');
  details.warnings = log.split('\n').filter((line) => /\b(WARN|ERROR)\b/.test(line));
  checks.noWarnings = details.warnings.length === 0;
} finally {
  if (app) app.cdp.close();
  for (const child of launched) if (child.exitCode === null) child.kill();
  await sleep(1500);
  rmSync(dataDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
}

const result = { details, checks, ok: Object.values(checks).every(Boolean) };
console.log(JSON.stringify(result, null, 2));
process.exit(result.ok ? 0 : 1);
