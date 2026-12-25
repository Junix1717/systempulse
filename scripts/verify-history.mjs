// Verifica `get_history` en la app real (tarea 4.5, PHASE4 §6): pide los cuatro
// rangos por IPC, como hará la vista, y los compara con SQL escrito aparte.
//
// Arranca la app ella misma con una carpeta de datos temporal
// (SYSTEMPULSE_DATA_DIR) y una base sintética de 31 días con huecos: nunca toca
// el historial del usuario.
//
// Tarda unos 35 s. Uso: node scripts/verify-history.mjs <exe> <puerto>
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const exe = resolve(process.argv[2] ?? 'target/release/systempulse.exe');
const port = process.argv[3] ?? '9333';
const HOUR = 3_600_000;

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

const dataDir = mkdtempSync(join(tmpdir(), 'systempulse-verify-history-'));
const database = join(dataDir, 'systempulse.db');
const launched = [];
function launch() {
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
  return child;
}
async function closeApp(child) {
  await powershell(`(Get-Process -Id ${child.pid}).CloseMainWindow() | Out-Null`);
  await Promise.race([child.exited, sleep(15000)]);
}

/** Llena los tres niveles hasta ahora, como si la app llevara 31 días abierta. */
function fill(now) {
  const db = new DatabaseSync(database);
  try {
    db.exec(`BEGIN;
      DELETE FROM system_raw; DELETE FROM disk_raw; DELETE FROM net_raw;
      INSERT OR IGNORE INTO disks (id, mount_point, label) VALUES (900, 'X:', 'Prueba');
      INSERT OR IGNORE INTO interfaces (id, guid, name) VALUES (900, 'prueba', 'Prueba');`);
    for (const [level, step, rows] of [
      ['raw', 5000, 36000],
      ['1m', 60000, 44640],
      ['1h', HOUR, 744],
    ]) {
      const last = Math.floor(now / step) * step - step;
      // Cada nivel tiene un tramo sin filas y, aparte, filas sueltas con NULL.
      const rowsSql = `WITH RECURSIVE s(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM s WHERE i < ${rows}),
        t AS (SELECT ${last} - i * ${step} AS ts, i, 3 + i % 4 AS n FROM s WHERE i % 400 > 25)`;
      db.exec(`${rowsSql} INSERT INTO system_${level} (ts, n, cpu_avg, cpu_max, mem_used_avg,
          mem_used_max, mem_total, disk_read_avg, disk_read_max, disk_write_avg, disk_write_max,
          net_rx_avg, net_rx_max, net_tx_avg, net_tx_max)
        SELECT ts, n, iif(i % 9 = 0, NULL, i * 37 % 91), iif(i % 9 = 0, NULL, i * 37 % 91 + 9),
          8e9 + i * 1000, 9000000000 + i, 16000000000, i * 7919 % 100003, i * 7919 % 100003 + 5,
          i % 777, i % 777 + 1, i % 555, i % 555 + 1, i % 333, i % 333 + 1 FROM t;
        ${rowsSql} INSERT INTO disk_${level} (disk_id, ts, n, read_avg, read_max, write_avg, write_max)
        SELECT 900, ts, n, i % 1234, i % 1234 + 1, i % 432, i % 432 + 1 FROM t;
        ${rowsSql} INSERT INTO net_${level} (iface_id, ts, n, rx_avg, rx_max, tx_avg, tx_max)
        SELECT 900, ts, n, i % 2345, i % 2345 + 1, i % 543, i % 543 + 1 FROM t;`);
    }
    const until = (width) => Math.floor(now / width) * width;
    db.exec(`INSERT OR REPLACE INTO rollup_state VALUES ('1m', ${until(60000)}), ('1h', ${until(HOUR)});
      COMMIT;`);
  } finally {
    db.close();
  }
}

const close = (a, b) =>
  a === b ||
  (a !== null && b !== null && Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a), Math.abs(b)));

/** Diferencias entre una serie y la consulta de referencia. */
function compare(db, history, series, { points, stats, metric }) {
  const { startMs, stepMs } = history;
  const range = `ts >= ${startMs} AND ts < ${startMs + stepMs * series.avg.length}`;
  const mean = `sum(${metric}_avg * n) / sum(n) FILTER (WHERE ${metric}_avg IS NOT NULL)`;
  const expected = new Map(
    db
      .prepare(
        `SELECT (ts - ${startMs}) / ${stepMs} AS i, ${mean} AS avg, max(${metric}_max) AS max
         FROM ${points} AND ${range} GROUP BY i`,
      )
      .all()
      .map((row) => [row.i, row]),
  );
  let wrong = 0;
  series.avg.forEach((avg, i) => {
    const row = expected.get(i);
    if (!close(avg, row?.avg ?? null) || !close(series.max[i], row?.max ?? null)) wrong++;
  });
  const total = db
    .prepare(`SELECT ${mean} AS avg, max(${metric}_max) AS max FROM ${stats} AND ${range}`)
    .get();
  const known = db
    .prepare(`SELECT ${metric}_avg AS v FROM ${stats} AND ${range} AND v IS NOT NULL ORDER BY v`)
    .all();
  const p95 = known[Math.ceil((known.length * 95) / 100) - 1]?.v ?? null;
  for (const [key, value] of Object.entries({ avg: total.avg, max: total.max, p95 }))
    if (!close(series.stats[key], value)) wrong++;
  return { wrong, gaps: series.avg.filter((v) => v === null).length };
}

const checks = {};
const details = { ranges: {} };
try {
  // Un primer arranque para que la app cree la base.
  const setup = launch();
  const setupPage = await connect(port, { timeoutSeconds: 60 });
  await sleep(2000);
  await setupPage.close();
  await closeApp(setup);
  fill(Date.now());

  const app = launch();
  const cdp = await connect(port, { timeoutSeconds: 60 });
  await sleep(4000);
  const invoke = (args) =>
    cdp
      .evaluate(
        `(async () => {
      const start = performance.now();
      const history = await window.__TAURI_INTERNALS__.invoke('get_history', ${JSON.stringify(args)});
      return { ms: performance.now() - start, history };
    })().catch((error) => ({ error: String(error) }))`,
      )
      .then((result) => {
        if (result.error) throw new Error(`get_history: ${result.error}`);
        return result;
      });
  // Memoria del backend: working set y privada, en MB.
  details.memoryMB = {};
  const memory = async (moment) => {
    const text = await powershell(
      `$p = Get-Process -Id ${app.pid}; "$($p.WorkingSet64) $($p.PrivateMemorySize64)"`,
    );
    details.memoryMB[moment] = text.split(' ').map((v) => Math.round(v / 104857.6) / 10);
  };
  await memory('before');

  const db = new DatabaseSync(database, { readOnly: true });
  try {
    for (const [range, points, level, statsLevel] of [
      ['hour', 720, 'raw', 'raw'],
      ['day', 1440, '1m', '1m'],
      ['week', 1008, '1m', '1m'],
      ['month', 720, '1h', '1m'],
    ]) {
      // Las dos lecturas (la app y la referencia) deben ver las mismas filas: si
      // entre ellas se guardó un lote, se repite.
      let result;
      for (let attempt = 0; attempt < 3; attempt++) {
        const version = () => db.prepare('SELECT max(ts) AS ts FROM system_raw').get().ts;
        const before = version();
        const one = await invoke({ range, disk: 900, network: 900 });
        const all = await invoke({ range, disk: null, network: null });
        const from = (table, where) => ({
          points: `${table}_${level} WHERE ${where}`,
          stats: `${table}_${statsLevel} WHERE ${where}`,
        });
        const system = from('system', '1');
        const compared = [
          [one, 'cpu', { ...system, metric: 'cpu' }],
          [one, 'memory', { ...system, metric: 'mem_used' }],
          [one, 'diskRead', { ...from('disk', 'disk_id = 900'), metric: 'read' }],
          [one, 'diskWrite', { ...from('disk', 'disk_id = 900'), metric: 'write' }],
          [one, 'networkRx', { ...from('net', 'iface_id = 900'), metric: 'rx' }],
          [one, 'networkTx', { ...from('net', 'iface_id = 900'), metric: 'tx' }],
          [all, 'diskRead', { ...system, metric: 'disk_read' }],
          [all, 'diskWrite', { ...system, metric: 'disk_write' }],
          [all, 'networkRx', { ...system, metric: 'net_rx' }],
          [all, 'networkTx', { ...system, metric: 'net_tx' }],
        ].map(([source, name, spec]) => compare(db, source.history, source.history[name], spec));
        result = {
          points: one.history.cpu.avg.length,
          ms: [one.ms, all.ms].map(Math.round),
          mismatches: compared.reduce((sum, c) => sum + c.wrong, 0),
          cpuGaps: compared[0].gaps,
          devices: one.history.disks.some((d) => d.id === 900 && d.mountPoint === 'X:'),
          memoryTotal: one.history.memoryTotalBytes,
        };
        if (version() === before) break;
      }
      details.ranges[range] = result;
      checks[`${range}Matches`] =
        result.points === points && result.mismatches === 0 && result.devices;
      checks[`${range}HasGaps`] = result.cpuGaps > 0 && result.cpuGaps < points / 2;
      checks[`${range}Under200ms`] = Math.max(...result.ms) < 200;
    }
  } finally {
    db.close();
  }

  // Cambiar de rango muchas veces no debe acumular memoria: la segunda tanda no
  // puede añadir casi nada a la primera.
  await memory('afterChecks');
  for (const round of ['after40', 'after80', 'after120']) {
    for (let i = 0; i < 10; i++)
      for (const range of ['hour', 'day', 'week', 'month'])
        await invoke({ range, disk: null, network: null });
    await memory(round);
  }
  // Los hilos de `spawn_blocking` se cierran tras 10 s sin trabajo.
  await sleep(15000);
  await memory('idle15s');
  checks.memoryDoesNotGrow = details.memoryMB.after120[1] - details.memoryMB.after40[1] < 1;

  const rejected = await cdp.evaluate(
    `window.__TAURI_INTERNALS__.invoke('get_history', { range: 'century' }).then(() => null, String)`,
  );
  checks.unknownRangeRejected = typeof rejected === 'string';
  await cdp.close();
  await closeApp(app);
  details.warnings = readdirSync(join(dataDir, 'logs'))
    .map((name) => readFileSync(join(dataDir, 'logs', name), 'utf8'))
    .join('')
    .split('\n')
    .filter((line) => / (WARN|ERROR) /.test(line));
  checks.noWarnings = details.warnings.length === 0;
} finally {
  for (const child of launched) if (child.exitCode === null) child.kill();
  await sleep(2000);
  rmSync(dataDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
}

const result = { details, checks, ok: Object.values(checks).every(Boolean) };
console.log(JSON.stringify(result, null, 2));
process.exit(result.ok ? 0 : 1);
