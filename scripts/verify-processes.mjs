// Verifica en la ventana real la vista Procesos (tarea 3.7, PHASE3 §11):
// - con >= 500 procesos reales (lanza procesos `ping` ociosos, cada uno con su
//   conhost, y los cierra al acabar), el número de filas coincide con
//   Get-Process y el DOM solo crea las filas visibles;
// - el scroll va a > 50 fps: gesto de rueda sintetizado por CDP
//   (Input.synthesizeScrollGesture) mientras la página cuenta los fotogramas
//   con requestAnimationFrame;
// - la búsqueda (por nombre y por PID) y el orden por columna se ven en
//   pantalla en < 100 ms (desde el evento hasta el primer fotograma correcto);
// - el detalle de la propia app coincide con Get-Process (ruta, usuario, PID
//   del padre e inicio) y su memoria con PDH `Working Set - Private`;
// - el detalle de System (PID 4) dice «Parcial» sin error;
// - nada se desborda en la ventana mínima (960 × 600) y no hay errores.
//
// La ventana debe estar a la vista: tapada o minimizada, WebView2 no pinta y
// los fotogramas no cuentan.
//
// Uso: node scripts/verify-processes.mjs <puerto> [--screenshots <carpeta>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile, spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;
const TARGET = 500;
const MIB = 1024 ** 2;

async function powershell(script) {
  const { stdout } = await promisify(execFile)(
    'powershell',
    ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
    { maxBuffer: 1 << 20 },
  );
  return JSON.parse(stdout);
}

const cdp = await connect(port);
const helpers = [];
const spawnHelpers = (count) => {
  for (let i = 0; i < count; i++) {
    helpers.push(spawn('ping', ['-n', '900', '127.0.0.1'], { stdio: 'ignore', windowsHide: true }));
  }
};

const pageData = (key) =>
  cdp.evaluate(`document.querySelector('sp-processes-page')?.dataset.${key} ?? null`);
const count = async () => Number(await pageData('count'));

/** Filas pintadas: [nombre, PID, CPU, memoria]. */
const rowsJs = `[...document.querySelectorAll('.table__body [role="row"]')].map((row) =>
  [...row.querySelectorAll('[role="gridcell"]')].map((cell) =>
    cell.textContent.replaceAll('\\u00a0', ' ').trim()))`;
const text = (id) =>
  cdp.evaluate(`document.querySelector('[data-testid="${id}"]')?.textContent
    .replaceAll('\\u00a0', ' ').replace(/\\s+/g, ' ').trim() ?? null`);

/**
 * Ejecuta `action` en la página y mide hasta el primer fotograma en que
 * `ready(filas)` se cumple. Devuelve los ms, o null si no llega en 2 s.
 */
const timed = (action, ready) =>
  cdp.evaluate(`(async () => {
    const rows = () => ${rowsJs};
    const start = performance.now();
    ${action};
    while (performance.now() - start < 2000) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      if ((${ready})(rows())) return performance.now() - start;
    }
    return null;
  })()`);
const search = (query, ready) =>
  timed(
    `const input = document.querySelector('[data-testid="process-search"]');
     input.value = ${JSON.stringify(query)};
     input.dispatchEvent(new Event('input', { bubbles: true }))`,
    ready,
  );
const sortBy = (key, ready) =>
  timed(`document.querySelector('[data-sort="${key}"]').click()`, ready);

const parseBytes = (value) => {
  const match = value?.match(/([\d.,]+)\s*(B|KB|MB|GB|TB)/);
  if (!match) return null;
  return (
    Number(match[1].replace(/\./g, '').replace(',', '.')) *
    1024 ** ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(match[2])
  );
};

const overflow = () =>
  cdp.evaluate(`[...document.querySelectorAll('.content, .table__cell, .sp-subtitle, dd, .page__header')]
    .filter((el) => el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).textOverflow !== 'ellipsis')
    .map((el) => el.tagName + '.' + el.className + ': ' + el.textContent.trim().slice(0, 60))`);
const screenshot = async (name) => {
  if (!shotsDir) return;
  mkdirSync(shotsDir, { recursive: true });
  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(shotsDir, `${name}.png`), Buffer.from(shot.result.data, 'base64'));
};

let result;
try {
  // Abrir la vista.
  const link = `document.querySelector('.sidebar__link[href="/processes"]')`;
  for (let i = 0; i < 60 && !(await cdp.evaluate(`Boolean(${link})`)); i++) await sleep(500);
  await cdp.evaluate(`${link}.click()`);
  for (let i = 0; i < 20 && !((await count()) > 0); i++) await sleep(500);
  const initial = await count();

  // Hasta >= 500 procesos: cada ping trae su conhost.
  // Siempre algunos, para que la búsqueda por nombre tenga qué encontrar.
  for (let round = 0; round < 4 && (round === 0 || (await count()) < TARGET + 10); round++) {
    spawnHelpers(Math.max(10, Math.ceil((TARGET + 20 - (await count())) / 2)));
    for (let i = 0; i < 10 && (await count()) < TARGET + 10; i++) await sleep(1000);
  }
  await sleep(2000);

  // Número de procesos frente a Get-Process (sin el PID 0), en el mismo segundo.
  const [domCount, psCount] = await Promise.all([
    (async () => {
      await sleep(700);
      return count();
    })(),
    powershell('(Get-Process | Where-Object Id -ne 0).Count'),
  ]);
  const paintedRows = await cdp.evaluate(`${rowsJs}.length`);

  // Scroll: un gesto de rueda hacia abajo y otro hacia arriba.
  const box = await cdp.evaluate(`(() => {
    const r = document.querySelector('.table__body').getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  })()`);
  const scroll = {};
  for (const [direction, distance] of [
    ['down', -6000],
    ['up', 6000],
  ]) {
    await cdp.evaluate(`(() => {
      // Cada medición tiene su número: el bucle de la anterior se para solo.
      const run = (window.__spRun = (window.__spRun ?? 0) + 1);
      window.__spFrames = []; window.__spMaxRows = 0;
      const body = document.querySelector('.table__body');
      window.__spStartTop = body.scrollTop;
      const tick = (t) => {
        window.__spFrames.push(t);
        window.__spMaxRows = Math.max(window.__spMaxRows, body.querySelectorAll('[role="row"]').length);
        if (window.__spRun === run) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    })()`);
    await cdp.send('Input.synthesizeScrollGesture', {
      x: box.x,
      y: box.y,
      yDistance: distance,
      speed: 2400,
      gestureSourceType: 'mouse',
    });
    scroll[direction] = await cdp.evaluate(`(() => {
      window.__spRun++;
      const frames = window.__spFrames;
      const gaps = frames.slice(1).map((t, i) => t - frames[i]).sort((a, b) => a - b);
      const seconds = (frames.at(-1) - frames[0]) / 1000;
      return {
        fps: Math.round(((frames.length - 1) / seconds) * 10) / 10,
        seconds: Math.round(seconds * 10) / 10,
        p95FrameMs: Math.round(gaps[Math.floor(gaps.length * 0.95)] * 10) / 10,
        slowFrames: gaps.filter((gap) => gap > 33.4).length,
        movedPx: Math.round(Math.abs(document.querySelector('.table__body').scrollTop - window.__spStartTop)),
        maxRows: window.__spMaxRows,
      };
    })()`);
  }

  // Búsqueda y orden, tres veces cada uno; cuenta la peor.
  const latency = { searchName: [], searchPid: [], clear: [], sortName: [], sortMemory: [] };
  const appPid = await powershell(
    `(Get-Process systempulse | Sort-Object StartTime -Descending | Select-Object -First 1).Id`,
  );
  for (let i = 0; i < 3; i++) {
    latency.searchName.push(
      await search('PING', `(rows) => rows.length > 0 && rows.every((r) => /ping/i.test(r[0]))`),
    );
    latency.searchPid.push(
      await search(String(appPid), `(rows) => rows.some((r) => r[1] === '${appPid}')`),
    );
    latency.clear.push(await search('', `(rows) => rows.length > 15`));
    latency.sortName.push(
      await sortBy(
        'name',
        `(rows) => document.querySelector('[aria-sort="ascending"] [data-sort="name"]') &&
          rows.length > 1 && rows[0][0].localeCompare(rows[1][0], 'es', { sensitivity: 'base' }) <= 0`,
      ),
    );
    latency.sortMemory.push(
      await sortBy(
        'memory',
        `(rows) => document.querySelector('[aria-sort="descending"] [data-sort="memory"]') !== null`,
      ),
    );
  }
  const worst = Object.fromEntries(
    Object.entries(latency).map(([key, values]) => [
      key,
      values.includes(null) ? null : Math.round(Math.max(...values) * 10) / 10,
    ]),
  );
  // Vuelve al orden por CPU.
  await sortBy('cpu', `() => document.querySelector('[aria-sort="descending"] [data-sort="cpu"]')`);

  // Detalle de la propia app frente a Get-Process y PDH.
  const choose = async (pid) => {
    await search(String(pid), `(rows) => rows.some((r) => r[1] === '${pid}')`);
    await cdp.evaluate(`[...document.querySelectorAll('.table__body [role="row"]')]
      .find((row) => row.querySelectorAll('[role="gridcell"]')[1].textContent.trim() === '${pid}')
      .querySelector('[role="gridcell"]').click()`);
    for (let i = 0; i < 20; i++) {
      await sleep(250);
      if ((await text('detail-pid')) === String(pid)) break;
    }
    await sleep(1200); // Una muestra más del consumo en vivo.
  };
  await choose(appPid);
  const [appDetail, appTruth] = await Promise.all([
    (async () => ({
      path: await text('detail-path'),
      user: await text('detail-user'),
      parent: await text('detail-parent'),
      start: await text('detail-start'),
      memory: await text('detail-memory'),
      partial: await text('detail-partial'),
      error: await text('detail-error'),
    }))(),
    powershell(`$p = Get-Process -Id ${appPid}
      $cim = Get-CimInstance Win32_Process -Filter "ProcessId=${appPid}"
      $owner = Invoke-CimMethod -InputObject $cim -MethodName GetOwner
      $mem = (Get-Counter "\\Process(systempulse)\\Working Set - Private").CounterSamples[0].CookedValue
      [pscustomobject]@{ Path = $p.Path; User = $owner.User; ParentPid = $cim.ParentProcessId
        StartMs = [DateTimeOffset]::new($p.StartTime).ToUnixTimeMilliseconds(); PrivateBytes = $mem } | ConvertTo-Json`),
  ]);
  const shownStart = await cdp.evaluate(
    `new Intl.DateTimeFormat('es', { dateStyle: 'short', timeStyle: 'medium' }).format(${appTruth.StartMs})`,
  );
  const shownMemory = parseBytes(appDetail.memory);
  await screenshot('processes-detail');

  // System: Windows niega la ruta y el usuario sin elevación.
  await choose(4);
  const system = {
    partial: await text('detail-partial'),
    path: await text('detail-path'),
    error: await text('detail-error'),
  };

  // Ventana mínima.
  await search('', `(rows) => rows.length > 15`);
  const overflowNow = await overflow();
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 960,
    height: 600,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(600);
  const overflowMinimum = await overflow();
  const minimumRows = await cdp.evaluate(`${rowsJs}.length`);
  await screenshot('processes-minimum');
  await cdp.send('Emulation.clearDeviceMetricsOverride');
  await sleep(300);
  await screenshot('processes');

  const checks = {
    atLeast500: domCount >= TARGET,
    countMatchesGetProcess: Math.abs(domCount - psCount) <= Math.max(10, psCount * 0.03),
    onlyVisibleRowsInDom: paintedRows > 0 && paintedRows < 80,
    scrollMoved: scroll.down.movedPx > 3000 && scroll.up.movedPx > 3000,
    scrollAbove50Fps: scroll.down.fps > 50 && scroll.up.fps > 50,
    rowsStayVirtual: scroll.down.maxRows < 80 && scroll.up.maxRows < 80,
    searchUnder100ms:
      worst.searchName !== null &&
      worst.searchPid !== null &&
      worst.clear !== null &&
      Math.max(worst.searchName, worst.searchPid, worst.clear) < 100,
    sortUnder100ms:
      worst.sortName !== null &&
      worst.sortMemory !== null &&
      Math.max(worst.sortName, worst.sortMemory) < 100,
    appPathMatches: appDetail.path === appTruth.Path,
    appUserMatches: appDetail.user === appTruth.User,
    appParentMatches: appDetail.parent?.endsWith(`(${appTruth.ParentPid})`) === true,
    appStartMatches: appDetail.start === shownStart,
    appMemoryMatchesPdh:
      shownMemory !== null &&
      Math.abs(shownMemory - appTruth.PrivateBytes) <= 0.15 * appTruth.PrivateBytes + 4 * MIB,
    appNotPartial: appDetail.partial === null && appDetail.error === null,
    systemPartialWithoutError:
      system.partial?.startsWith('Parcial') === true &&
      system.error === null &&
      system.path?.startsWith('—') === true,
    nothingOverflows: overflowNow.length === 0 && overflowMinimum.length === 0 && minimumRows > 5,
    noConsoleErrors: cdp.consoleErrors.length === 0,
  };
  result = {
    processes: {
      initial,
      helpers: helpers.length,
      dom: domCount,
      getProcess: psCount,
      paintedRows,
    },
    scroll,
    latencyMs: worst,
    app: {
      memoryMB: {
        dom: shownMemory && Math.round((shownMemory / MIB) * 10) / 10,
        pdh: Math.round((appTruth.PrivateBytes / MIB) * 10) / 10,
      },
      startShown: appDetail.start === shownStart,
    },
    system,
    overflow: { current: overflowNow, minimum: overflowMinimum },
    consoleErrors: cdp.consoleErrors,
    checks,
    ok: Object.values(checks).every(Boolean),
  };
} finally {
  // Espera a que terminen (con su conhost) para no dejárselos a la siguiente ejecución.
  const exited = helpers.map((helper) => new Promise((resolve) => helper.once('exit', resolve)));
  for (const helper of helpers) helper.kill();
  await Promise.all(exited);
  await sleep(2000);
  cdp.close();
}
console.log(JSON.stringify(result, null, 2));
process.exit(result?.ok ? 0 : 1);
