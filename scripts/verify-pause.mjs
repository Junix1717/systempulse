// Verifica en la ventana real la pausa con la ventana minimizada (tarea 3.8,
// PHASE3 §11):
// - con la vista Procesos abierta (dos streams: sistema y procesos), minimiza
//   la ventana con ShowWindow y espera 30 s;
// - el log del backend dice que el envío se pausó y se reanudó, con el mismo
//   contador de mensajes enviados (`sent`) en las dos líneas: 0 mensajes IPC
//   durante la pausa;
// - la página tampoco recibe nada (`data-received` del shell no cambia),
//   pero el sampler sigue muestreando (get_recent trae muestras nuevas);
// - al restaurar vuelven los datos, los streams son los mismos (no se
//   reabren) y las series no tienen hueco: la mayor separación entre dos
//   muestras seguidas sigue siendo de un intervalo;
// - la lista de procesos se actualiza otra vez y no hay errores en la consola.
//
// Uso: node scripts/verify-pause.mjs <puerto> [--seconds N]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile } from 'node:child_process';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const secondsArg = process.argv.indexOf('--seconds');
const PAUSE_SECONDS = secondsArg > 0 ? Number(process.argv[secondsArg + 1]) : 30;
/** Intervalo de 1 s; el sampler puede saltarse un plazo (SamplerStats::skipped). */
const MAX_GAP_MS = 2100;

const logsDir = join(process.env.LOCALAPPDATA ?? '', 'SystemPulse', 'logs');
/** El log más reciente (un archivo por día UTC). */
function latestLog() {
  const files = readdirSync(logsDir)
    .filter((name) => name.endsWith('.log'))
    .map((name) => join(logsDir, name));
  return files.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
}

const run = (script) =>
  promisify(execFile)(
    'powershell',
    ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
    { windowsHide: true },
  );

/**
 * Handle de la ventana de systempulse.exe. Se lee **antes** de minimizar:
 * minimizada, `MainWindowHandle` pasa a ser otra ventana del proceso.
 */
async function windowHandle() {
  const { stdout } = await run(
    `$p = @(Get-Process -Name systempulse -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 })
if ($p.Count -ne 1) { throw "se esperaba una ventana de systempulse y hay $($p.Count)" }
$p[0].MainWindowHandle.ToInt64()`,
  );
  return stdout.trim();
}

/** Minimiza (6) o restaura (9) la ventana. */
async function showWindow(handle, command) {
  await run(
    `Add-Type -Namespace Sp -Name W -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr h, int c);'
[void][Sp.W]::ShowWindow([System.IntPtr]${handle}, ${command})`,
  );
}

const cdp = await connect(port);
const shellData = (key) =>
  cdp.evaluate(`document.querySelector('sp-shell')?.dataset.${key} ?? null`);
const pageData = (key) =>
  cdp.evaluate(`document.querySelector('sp-processes-page')?.dataset.${key} ?? null`);
const lastRecentTs = () =>
  cdp.evaluate(
    `window.__TAURI_INTERNALS__.invoke('get_recent').then((r) => r.at(-1)?.tsMs ?? null)`,
  );
/** Primera fila de la tabla de procesos (cambia cuando llega una lista nueva). */
const listStamp = () =>
  cdp.evaluate(`[...document.querySelectorAll('.table__body [role="row"]')].slice(0, 5)
    .map((row) => row.textContent).join('|')`);

let result;
let minimized = false;
const handle = await windowHandle();
try {
  await cdp.evaluate(`document.querySelector('[data-testid="nav-processes"]').click()`);
  for (let i = 0; i < 20 && !(await pageData('count')); i++) await sleep(500);
  await sleep(2000);

  const before = {
    shellStream: await shellData('streamId'),
    processStream: await pageData('streamId'),
    received: Number(await shellData('received')),
    samples: Number(await shellData('samples')),
    recentTs: await lastRecentTs(),
  };
  const log = latestLog();
  const logOffset = statSync(log).size;

  await showWindow(handle, 6);
  minimized = true;
  await sleep(2000);
  const receivedAtPause = Number(await shellData('received'));
  await sleep(PAUSE_SECONDS * 1000);
  const during = {
    received: Number(await shellData('received')),
    recentTs: await lastRecentTs(),
  };

  await showWindow(handle, 9);
  minimized = false;
  const stampAtRestore = await listStamp();
  await sleep(4000);
  // El primer snapshot con procesos llega un ciclo después de reanudar.
  let listUpdated = false;
  for (let i = 0; i < 10 && !listUpdated; i++) {
    listUpdated = (await listStamp()) !== stampAtRestore;
    if (!listUpdated) await sleep(500);
  }
  const after = {
    shellStream: await shellData('streamId'),
    processStream: await pageData('streamId'),
    received: Number(await shellData('received')),
    samples: Number(await shellData('samples')),
    maxGapMs: Number(await shellData('maxGapMs')),
  };

  await sleep(1500); // el log se escribe desde un hilo aparte
  const lines = readFileSync(log).subarray(logOffset).toString('utf8').split('\n');
  const find = (text) => lines.filter((line) => line.includes(text));
  const paused = find('envío a la ventana en pausa');
  const resumed = find('envío a la ventana reanudado');
  const sentOf = (line) => Number(/sent=(\d+)/.exec(line ?? '')?.[1] ?? NaN);
  const timeOf = (line) => Date.parse((line ?? '').slice(0, 27));
  const pausedFor = (timeOf(resumed[0]) - timeOf(paused[0])) / 1000;

  const checks = {
    pausedOnceInLog: paused.length === 1,
    resumedOnceInLog: resumed.length === 1,
    zeroMessagesWhilePaused: paused.length === 1 && sentOf(paused[0]) === sentOf(resumed[0]),
    pausedLongEnough: pausedFor >= PAUSE_SECONDS,
    pageReceivedNothing: during.received === receivedAtPause,
    samplerKeptSampling: during.recentTs - before.recentTs >= (PAUSE_SECONDS - 2) * 1000,
    streamsNotReopened:
      after.shellStream === before.shellStream && after.processStream === before.processStream,
    liveAgain: after.received > during.received,
    noGapInSeries: after.maxGapMs > 0 && after.maxGapMs <= MAX_GAP_MS,
    seriesFilled: after.samples >= Math.min(300, before.samples + PAUSE_SECONDS),
    processListUpdated: listUpdated,
    streamsInLog: /streams=2/.test(paused[0] ?? ''),
    noConsoleErrors: cdp.consoleErrors.length === 0,
  };
  result = {
    pauseSeconds: PAUSE_SECONDS,
    pausedForSeconds: pausedFor,
    sentAtPause: sentOf(paused[0]),
    sentAtResume: sentOf(resumed[0]),
    received: {
      before: before.received,
      atPause: receivedAtPause,
      during: during.received,
      after: after.received,
    },
    samples: { before: before.samples, after: after.samples },
    maxGapMs: after.maxGapMs,
    consoleErrors: cdp.consoleErrors,
    checks,
    ok: Object.values(checks).every(Boolean),
  };
} finally {
  if (minimized) await showWindow(handle, 9).catch(() => undefined);
  await cdp.close();
}

console.log(JSON.stringify(result, null, 2));
process.exit(result?.ok ? 0 : 1);
