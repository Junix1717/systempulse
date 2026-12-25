// Verifica en la app real el intervalo en caliente y settings.json (tarea
// 3.12, PHASE3 §11). Arranca la app ella misma, porque tiene que reiniciarla:
//
// 1. Con la app abierta, `update_settings` pasa el intervalo a 2 s: el
//    archivo lo guarda, el log dice que el sampler cambió de intervalo y las
//    muestras llegan cada ~2 s, sin reiniciar nada (el stream es el mismo).
// 2. Un intervalo de 400 ms se rechaza con un error y no cambia nada.
// 3. Tras reiniciar, la app arranca a 2 s (log `interval_ms=2000`).
//    Después se vuelve al intervalo original en caliente.
// 4. Con un settings.json corrupto, la app arranca con los valores por
//    defecto (y la retención máxima, para no borrar historial), lo avisa en el log y no toca el archivo.
//
// Usa una carpeta de datos temporal (SYSTEMPULSE_DATA_DIR): nunca toca los ajustes
// del usuario. Se niega a empezar si ya hay una instancia de la app abierta.
//
// Uso: node scripts/verify-settings.mjs <exe> <puerto>
//   (por ejemplo, target\debug\systempulse.exe 9333)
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
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const exe = resolve(process.argv[2] ?? 'target/debug/systempulse.exe');
const port = process.argv[3] ?? '9333';
const dataDir = mkdtempSync(join(tmpdir(), 'systempulse-verify-settings-'));
const settingsFile = join(dataDir, 'settings.json');
const logsDir = join(dataDir, 'logs');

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

function latestLog() {
  if (!existsSync(logsDir)) return undefined;
  const files = readdirSync(logsDir)
    .filter((name) => name.endsWith('.log'))
    .map((name) => join(logsDir, name));
  return files.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
}

/** Arranca la app; devuelve el proceso, la conexión CDP y desde dónde leer el log. */
async function launch() {
  const log = latestLog();
  const offset = log ? statSync(log).size : 0;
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
  for (let i = 0; i < 40; i++) {
    if (await cdp.evaluate(`document.querySelector('sp-shell')?.dataset.streamId ?? null`)) break;
    await sleep(250);
  }
  /** Líneas del log escritas desde el arranque (si el día UTC cambia, otro archivo). */
  const logSince = () => {
    const now = latestLog();
    const text = readFileSync(now).subarray(now === log ? offset : 0);
    return text.toString('utf8');
  };
  return { child, exited, cdp, logSince };
}

/** Cierra la ventana como un usuario y espera a que el proceso termine. */
async function close(app) {
  await app.cdp.close();
  await powershell(`(Get-Process -Id ${app.child.pid}).CloseMainWindow() | Out-Null`);
  const code = await Promise.race([app.exited, sleep(15000).then(() => 'timeout')]);
  if (code === 'timeout') app.child.kill();
  await sleep(2000); // los procesos de WebView2 y el puerto de depuración
  return code !== 'timeout';
}

const invoke = (cdp, cmd, args = {}) =>
  cdp.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})
    .then((value) => ({ value }), (error) => ({ error: String(error) }))`);

/** Separación entre las últimas `n` muestras del ring buffer, en ms. */
async function recentGaps(cdp, n) {
  const { value } = await invoke(cdp, 'get_recent');
  const ts = value.slice(-n - 1).map((snapshot) => snapshot.tsMs);
  return ts.slice(1).map((t, i) => t - ts[i]);
}
const near = (gaps, ms) => gaps.length > 0 && gaps.every((gap) => Math.abs(gap - ms) <= ms * 0.2);
const fileInterval = () => JSON.parse(readFileSync(settingsFile, 'utf8')).sampleIntervalMs;

if ((await running()) > 0) {
  console.error('Hay una instancia de systempulse abierta: ciérrala antes de ejecutar el script.');
  process.exit(2);
}
const checks = {};
const details = {};
let app;
try {
  // 1. Intervalo en caliente.
  app = await launch();
  const original = (await invoke(app.cdp, 'get_settings')).value;
  const streamBefore = await app.cdp.evaluate(
    `document.querySelector('sp-shell').dataset.streamId`,
  );
  const slow = { ...original, sampleIntervalMs: 2000 };
  const updated = await invoke(app.cdp, 'update_settings', { settings: slow });
  checks.updateAccepted = updated.value?.sampleIntervalMs === 2000;
  checks.fileSaved = fileInterval() === 2000;
  await sleep(10000);
  details.hotGaps = await recentGaps(app.cdp, 4);
  checks.hotChangeApplied = near(details.hotGaps, 2000);
  checks.sameStream =
    (await app.cdp.evaluate(`document.querySelector('sp-shell').dataset.streamId`)) ===
    streamBefore;
  checks.changeLogged = /intervalo del sampler cambiado .*to_ms=2000/.test(app.logSince());

  // 2. Un valor fuera de rango no cambia nada.
  const rejected = await invoke(app.cdp, 'update_settings', {
    settings: { ...slow, sampleIntervalMs: 400 },
  });
  details.rejection = rejected.error ?? null;
  checks.invalidRejected = /fuera del rango/.test(rejected.error ?? '');
  checks.invalidNotSaved = fileInterval() === 2000;
  checks.invalidNotApplied =
    (await invoke(app.cdp, 'get_settings')).value.sampleIntervalMs === 2000;
  checks.closedInOrder1 = await close(app);
  app = null;

  // 3. Sobrevive al reinicio; luego se vuelve al original en caliente.
  app = await launch();
  checks.persisted = (await invoke(app.cdp, 'get_settings')).value.sampleIntervalMs === 2000;
  checks.startedWithSavedInterval = /sampler en marcha interval_ms=2000/.test(app.logSince());
  await sleep(9000);
  details.restartGaps = await recentGaps(app.cdp, 3);
  checks.restartInterval = near(details.restartGaps, 2000);
  await invoke(app.cdp, 'update_settings', { settings: original });
  await sleep(2000 + original.sampleIntervalMs * 6);
  details.backGaps = await recentGaps(app.cdp, 4);
  checks.backToOriginal = near(details.backGaps, original.sampleIntervalMs);
  checks.closedInOrder2 = await close(app);
  app = null;

  // 4. Archivo corrupto: valores por defecto, aviso y el archivo intacto.
  const corrupt = '{ "sampleIntervalMs": 2000, esto no es JSON';
  writeFileSync(settingsFile, corrupt);
  app = await launch();
  const defaults = {
    sampleIntervalMs: 1000,
    theme: 'system',
    byteUnits: 'binary',
    networkUnits: 'bits',
    storeIntervalMs: 5000,
    // No se sabe qué retención había: la máxima, para no borrar nada.
    rawRetentionHours: 168,
    minuteRetentionDays: 90,
    hourRetentionDays: 365,
  };
  checks.corruptGivesDefaults =
    JSON.stringify((await invoke(app.cdp, 'get_settings')).value) === JSON.stringify(defaults);
  checks.corruptWarned = /WARN .*settings\.json no es válido/.test(app.logSince());
  checks.corruptFileUntouched = readFileSync(settingsFile, 'utf8') === corrupt;
  checks.noConsoleErrors = app.cdp.consoleErrors.length === 0;
  checks.closedInOrder3 = await close(app);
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
