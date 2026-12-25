// Verifica en la app real que el historial se guarda, se agrega y caduca
// (tareas 4.2 a 4.4, PHASE4 §5).
// Arranca la app ella misma, con una carpeta de datos temporal
// (SYSTEMPULSE_DATA_DIR): nunca toca el historial ni los ajustes del usuario.
//
// 1. La primera instancia guarda. Tras cerrarla en orden, cada ventana de 5 s
//    de la base coincide con la media y el máximo calculados aquí a partir de
//    las muestras de `get_recent`, incluida la última ventana.
// 2. Una segunda instancia abierta a la vez no escribe, y toma el relevo cuando
//    la primera se cierra.
// 3. Se termina la segunda a la fuerza: la base queda íntegra.
// 4. Agregados (4.3): con la app cerrada se añaden dos días de ventanas
//    sintéticas anteriores a las reales y se borra lo agregado. Al arrancar, la
//    app debe ponerse al día, y sus minutos y horas coincidir con los calculados
//    aquí.
// 5. Retención (4.4): también se añaden minutos y horas de hace más de 30 y 365
//    días. Al terminar, cada nivel empieza donde dice su plazo y no falta nada
//    de lo que debía quedarse.
//
// Tarda unos 90 s. Uso: node scripts/verify-store.mjs <exe> <puerto>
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
const WINDOW_MS = 5000;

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

const dataDir = mkdtempSync(join(tmpdir(), 'systempulse-verify-store-'));
const database = join(dataDir, 'systempulse.db');
const env = {
  ...process.env,
  SYSTEMPULSE_DATA_DIR: dataDir,
  // Igual en las dos: comparten el proceso de WebView2.
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
};
const launched = [];
function launch() {
  const child = spawn(exe, [], { env, stdio: 'ignore' });
  child.exited = new Promise((done) => child.once('exit', done));
  launched.push(child);
  return child;
}
const log = () =>
  readdirSync(join(dataDir, 'logs'))
    .map((name) => readFileSync(join(dataDir, 'logs', name), 'utf8'))
    .join('');
function query(sql) {
  const db = new DatabaseSync(database, { readOnly: true });
  try {
    return db.prepare(sql).all();
  } finally {
    db.close();
  }
}

/** Ventanas de 5 s calculadas aparte, a partir de los snapshots. */
function reference(snapshots) {
  const windows = new Map();
  for (const s of snapshots) {
    const ts = Math.floor(s.tsMs / WINDOW_MS) * WINDOW_MS;
    windows.set(ts, [...(windows.get(ts) ?? []), s]);
  }
  const stats = (values) => {
    const known = values.filter((v) => v !== null);
    if (known.length === 0) return [null, null];
    return [known.reduce((a, b) => a + b) / known.length, Math.max(...known)];
  };
  const sum = (items, key) => {
    const known = items.map((i) => i[key]).filter((v) => v !== null);
    return known.length ? known.reduce((a, b) => a + b) : null;
  };
  return new Map(
    [...windows].map(([ts, all]) => [
      ts,
      [
        all.length,
        ...stats(all.map((s) => s.cpu.totalPct)),
        ...stats(all.map((s) => s.memory.usedBytes)),
        ...stats(all.map((s) => sum(s.disks, 'readBps'))),
        ...stats(all.map((s) => sum(s.disks, 'writeBps'))),
        ...stats(all.map((s) => sum(s.networks, 'rxBps'))),
        ...stats(all.map((s) => sum(s.networks, 'txBps'))),
      ],
    ]),
  );
}

/** Dos días de ventanas crudas que acaban dos horas antes de `end`, con huecos. */
function insertHistory(end) {
  const db = new DatabaseSync(database);
  try {
    const insert = db.prepare(
      'INSERT INTO system_raw (ts, n, cpu_avg, cpu_max, net_rx_avg, net_rx_max) VALUES (?, ?, ?, ?, ?, ?)',
    );
    const last = Math.floor(end / WINDOW_MS) * WINDOW_MS - 2 * 3_600_000;
    db.exec('BEGIN');
    for (const level of ['1m', '1h'])
      for (const table of ['system', 'disk', 'net']) db.exec(`DELETE FROM ${table}_${level}`);
    db.exec('DELETE FROM rollup_state');
    let count = 0;
    for (let i = 0; i < 34560; i++) {
      if (i % 997 < 40 || i % 13 === 0) continue;
      const cpu = i % 17 === 0 ? null : (i * 37) % 101;
      const rx = (i * 7919) % 100003;
      insert.run(last - i * WINDOW_MS, 1 + (i % 5), cpu, cpu, rx, rx * 2);
      count++;
    }
    // Hace 40 días, doce de minutos sueltos; hace 400, cien de horas.
    const day = 24 * 3_600_000;
    for (const [level, start, length, step] of [
      ['1m', 40 * day, 12 * day, 600_000],
      ['1h', 400 * day, 100 * day, 3_600_000],
    ]) {
      const old = db.prepare(
        `INSERT INTO system_${level} (ts, n, cpu_avg, cpu_min, cpu_max) VALUES (?, 60, ?, ?, ?)`,
      );
      const from = Math.floor((end - start) / 3_600_000) * 3_600_000;
      for (let ts = from; ts < from + length; ts += step) {
        const cpu = (ts / step) % 90;
        old.run(ts, cpu, cpu / 2, cpu + 10);
      }
    }
    db.exec('COMMIT');
    return count;
  } finally {
    db.close();
  }
}

/** Agregados calculados aparte: una fila por minuto u hora (`width`, en ms). */
function aggregate(rows, width, end) {
  const groups = new Map();
  for (const row of rows) {
    const ts = Math.floor(row.ts / width) * width;
    if (ts < end) groups.set(ts, [...(groups.get(ts) ?? []), row]);
  }
  return [...groups].map(([ts, all]) => {
    const known = all.filter((r) => r.avg !== null);
    const sorted = known.map((r) => r.avg).sort((a, b) => a - b);
    const weight = known.reduce((sum, r) => sum + r.n, 0);
    return {
      ts,
      n: all.reduce((sum, r) => sum + r.n, 0),
      avg: known.length ? known.reduce((sum, r) => sum + r.avg * r.n, 0) / weight : null,
      min: known.length ? Math.min(...known.map((r) => r.min)) : null,
      max: known.length ? Math.max(...known.map((r) => r.max)) : null,
      p95: sorted[Math.ceil((sorted.length * 95) / 100) - 1] ?? null,
    };
  });
}
const differences = (saved, expected, keys) =>
  Math.abs(saved.length - expected.length) +
  expected.filter((e, i) => !keys.every((key) => close(e[key], saved[i]?.[key] ?? null))).length;

const close = (a, b) =>
  a === b ||
  (a !== null && b !== null && Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a), Math.abs(b)));

const checks = {};
const details = {};
try {
  const first = launch();
  const cdp = await connect(port, { timeoutSeconds: 60 });
  await sleep(5000);
  const second = launch();
  await sleep(20000);
  const recent = await cdp.evaluate(`window.__TAURI_INTERNALS__.invoke('get_recent')`);
  await cdp.close();
  const closing = Date.now();
  await powershell(`(Get-Process -Id ${first.pid}).CloseMainWindow() | Out-Null`);
  checks.closedInOrder =
    (await Promise.race([first.exited, sleep(15000).then(() => 'timeout')])) !== 'timeout';
  details.closeMs = Date.now() - closing;
  const closed = log().match(/historial cerrado .*elapsed_ms=(\d+)/);
  details.flushMs = closed ? Number(closed[1]) : null;
  checks.flushedInUnderOneSecond = closed !== null && details.flushMs < 1000;

  // La última ventana pudo recibir muestras después de `get_recent`.
  const expected = reference(recent);
  const lastTs = Math.max(...expected.keys());
  const rows = query(
    `SELECT ts, n, cpu_avg, cpu_max, mem_used_avg, mem_used_max, disk_read_avg, disk_read_max,
       disk_write_avg, disk_write_max, net_rx_avg, net_rx_max, net_tx_avg, net_tx_max
     FROM system_raw ORDER BY ts`,
  );
  const saved = new Map(rows.map(({ ts, ...values }) => [ts, Object.values(values)]));
  details.windows = expected.size;
  details.mismatches = [...expected]
    .filter(([ts]) => ts !== lastTs)
    .filter(([ts, values]) => !values.every((v, i) => close(v, saved.get(ts)?.[i] ?? null)))
    .map(([ts, values]) => ({ ts, expected: values, saved: saved.get(ts) }));
  checks.valuesMatch = expected.size >= 4 && details.mismatches.length === 0;
  checks.lastWindowSaved = (saved.get(lastTs)?.[0] ?? 0) >= expected.get(lastTs)[0];
  checks.devicesSaved =
    query('SELECT count(*) AS c FROM disk_raw')[0].c > 0 &&
    query('SELECT count(*) AS c FROM net_raw')[0].c > 0;
  checks.secondInstanceDidNotWrite = /otra instancia de SystemPulse ya guarda/.test(log());

  // La segunda reintenta en cada lote (30 s): abre la base en uno y escribe en
  // el siguiente.
  const before = Math.max(...saved.keys());
  let after = 0;
  for (let i = 0; i < 75 && after === 0; i++) {
    await sleep(1000);
    after = query(`SELECT count(*) AS c FROM system_raw WHERE ts > ${before}`)[0].c;
  }
  details.windowsFromSecond = after;
  checks.secondTookOver = after > 0;
  second.kill();
  await second.exited;
  await sleep(1000);
  checks.integrityAfterKill =
    query('PRAGMA integrity_check')[0].integrity_check === 'ok' &&
    query('SELECT count(*) AS c FROM system_raw')[0].c >= saved.size + after;

  details.syntheticWindows = insertHistory(before);
  const RAW = 'SELECT ts, n, cpu_avg AS avg, cpu_avg AS min, cpu_max AS max FROM system_raw';
  const level = (name, p95) =>
    query(`SELECT ts, n, cpu_avg AS avg, cpu_min AS min, cpu_max AS max, ${p95} AS p95
           FROM system_${name} ORDER BY ts`);
  const seeded = { raw: query(RAW), minutes: level('1m', 'NULL'), hours: level('1h', 'cpu_p95') };
  const oldest = (name) => query(`SELECT min(ts) AS ts FROM system_${name}`)[0].ts;
  const starting = Date.now();
  const third = launch();
  const until = () =>
    Object.fromEntries(
      query('SELECT level, until_ts FROM rollup_state').map((r) => [r.level, r.until_ts]),
    );
  const newest = Math.floor(query('SELECT max(ts) AS ts FROM system_raw')[0].ts / 60000) * 60000;
  while (Date.now() - starting < 100000) {
    await sleep(250);
    if (
      until()['1m'] >= newest &&
      until()['1h'] >= Math.floor(newest / 3600000) * 3600000 &&
      oldest('1h') > seeded.hours[0].ts
    )
      break;
  }
  details.catchUpMs = Date.now() - starting;
  // `ts < end`: el minuto y la hora en curso no se agregan hasta completarse.
  const end = until();
  third.kill();
  await third.exited;
  await sleep(500);
  // Lo que había antes de arrancar más lo que se guardó después: la retención ya
  // ha borrado parte.
  const raw = [...new Map([...seeded.raw, ...query(RAW)].map((r) => [r.ts, r])).values()];
  const allMinutes = [...seeded.minutes, ...aggregate(raw, 60000, end['1m'])];
  const allHours = [...seeded.hours, ...aggregate(allMinutes, 3600000, end['1h'])];
  const kept = { raw: oldest('raw'), '1m': oldest('1m'), '1h': oldest('1h') };
  // Distancia entre la fila más antigua y su plazo, en minutos. El margen cubre
  // los huecos de los datos y que el corte baja al minuto o a la hora completa.
  const days = { raw: 2, '1m': 30, '1h': 365 };
  details.retentionOffMinutes = Object.fromEntries(
    Object.entries(kept).map(([name, ts]) => [
      name,
      Math.round((ts - (newest - days[name] * 24 * 3_600_000)) / 60000),
    ]),
  );
  checks.retentionApplied =
    seeded.raw[0].ts < kept.raw &&
    seeded.minutes[0].ts < kept['1m'] &&
    seeded.hours[0].ts < kept['1h'] &&
    Object.values(details.retentionOffMinutes).every((off) => Math.abs(off) <= 120);
  const expectedRaw = raw.filter((r) => r.ts >= kept.raw);
  checks.nothingElseDeleted = query(RAW).length === expectedRaw.length;
  const minutes = allMinutes.filter((r) => r.ts >= kept['1m']);
  const hours = allHours.filter((r) => r.ts >= kept['1h']);
  const stats = ['ts', 'n', 'avg', 'min', 'max'];
  details.minutes = minutes.length;
  details.hours = hours.length;
  details.minuteMismatches = differences(level('1m', 'NULL'), minutes, stats);
  details.hourMismatches = differences(level('1h', 'cpu_p95'), hours, [...stats, 'p95']);
  checks.caughtUp = end['1m'] >= newest;
  checks.minutesMatch = minutes.length > 2000 && details.minuteMismatches === 0;
  checks.hoursMatch = hours.length > 40 && details.hourMismatches === 0;
  checks.integrityAfterCatchUp = query('PRAGMA integrity_check')[0].integrity_check === 'ok';

  details.warnings = log()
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
