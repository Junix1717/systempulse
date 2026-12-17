// Verifica en la ventana real las vistas CPU y Memoria (tarea 3.6):
// - cada cifra coincide con el último snapshot del backend (`get_recent`), con
//   un formateador independiente del de la app;
// - y con las mismas fuentes de Windows que usan cpu-compare.ps1 y
//   memory-compare.ps1, leídas a la vez que el DOM:
//     CPU      PDH \Processor Information(_Total)\% Processor Time y Processor
//              Frequency (medias de 10 s); WMI Win32_Processor (modelo, núcleos)
//     Memoria  PDH \Memory\Available Bytes, Committed Bytes, Commit Limit;
//              WMI Win32_ComputerSystem.TotalPhysicalMemory y Win32_PageFileUsage;
// - el gráfico pinta y el selector de 60 s / 5 min responde;
// - la cuadrícula tiene un núcleo por procesador lógico, con P/E si la CPU es híbrida;
// - en la ventana mínima (960 × 600) nada se desborda.
//
// Uso: node scripts/verify-cpu-memory.mjs <puerto> [--screenshots <carpeta>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;
const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

/** Ejecuta PowerShell y devuelve su salida JSON. */
async function powershell(script) {
  const { stdout } = await promisify(execFile)(
    'powershell',
    ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
    { maxBuffer: 1 << 20 },
  );
  return JSON.parse(stdout);
}

const cdp = await connect(port);
const open = async (path) => {
  // La página puede estar aún cargando cuando CDP conecta.
  const link = `document.querySelector('.sidebar__link[href="/${path}"]')`;
  for (let i = 0; i < 60 && !(await cdp.evaluate(`Boolean(${link})`)); i++) await sleep(500);
  await cdp.evaluate(`${link}.click()`);
  await sleep(1500);
};

const readFacts = (page) =>
  cdp.evaluate(`(async () => {
    // Primero el DOM y después el backend: así la muestra que se ve ya está en
    // el ring buffer (al revés, podría llegar una nueva entre las dos lecturas).
    const facts = Object.fromEntries([...document.querySelectorAll('${page} [data-testid^="fact-"]')]
      .map((el) => [el.dataset.testid.slice(5),
        el.querySelector('dd').textContent.replaceAll('\\u00a0', ' ').trim()]));
    const recent = await window.__TAURI_INTERNALS__.invoke('get_recent');
    return { facts, recent: recent.slice(-3), at: Date.now() };
  })()`);

// Formato independiente del de la app, para no validarla consigo misma.
const fixed = (value, digits) =>
  new Intl.NumberFormat('es', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
function bytes(value) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  while (unit < units.length - 1 && Number(value.toFixed(unit ? 1 : 0)) >= 1024) {
    value /= 1024;
    unit++;
  }
  return `${unit ? fixed(value, 1) : Math.round(value)} ${units[unit]}`;
}
/** Texto «12,3 GB» → bytes. */
function parseBytes(text) {
  const [, number, unit] = text.match(/([\d.,]+)\s*(B|KB|MB|GB|TB)/);
  const power = ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(unit);
  return Number(number.replace(/\./g, '').replace(',', '.')) * 1024 ** power;
}
const parseNumber = (text) => Number(text.match(/[\d.,]+/)[0].replace(',', '.'));
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};
const mean = (values) => values.reduce((a, b) => a + b, 0) / values.length;

function expectedCpu({ cpu }) {
  return {
    usage: cpu.totalPct === null ? null : `${fixed(cpu.totalPct, 1)} %`,
    speed: cpu.nominalFreqMhz === null ? null : `${fixed(cpu.nominalFreqMhz / 1000, 2)} GHz`,
    effective:
      cpu.effectiveFreqMhz === null ? null : `${fixed(cpu.effectiveFreqMhz / 1000, 2)} GHz`,
  };
}
function expectedMemory({ memory: m }) {
  return {
    used: bytes(m.usedBytes),
    available: bytes(m.availableBytes),
    total: bytes(m.totalBytes),
    commit: `${bytes(m.commitUsedBytes)} de ${bytes(m.commitLimitBytes)}`,
  };
}
/** La muestra de la que salen todas las cifras: una de las tres últimas del backend. */
const matchedSnapshot = ({ facts, recent }, expected) =>
  recent.find((snapshot) =>
    Object.entries(expected(snapshot)).every(([id, want]) =>
      want === null ? facts[id].startsWith('—') : facts[id] === want,
    ),
  );
const matchesBackend = (read, expected) => matchedSnapshot(read, expected) !== undefined;

const overflow = () =>
  cdp.evaluate(`[...document.querySelectorAll('.content, dd, .sp-subtitle, sp-window-toggle')]
    .filter((el) => el.scrollWidth > el.clientWidth + 1)
    .map((el) => el.tagName + '.' + el.className + ': ' + el.textContent.trim().slice(0, 60))`);
const screenshot = async (name) => {
  if (!shotsDir) return;
  mkdirSync(shotsDir, { recursive: true });
  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(join(shotsDir, `${name}.png`), Buffer.from(shot.result.data, 'base64'));
};
async function layoutAtMinimum(name) {
  const current = await overflow();
  await screenshot(name);
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width: 960,
    height: 600,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await sleep(500);
  const minimum = await overflow();
  await screenshot(`${name}-minimum`);
  await cdp.send('Emulation.clearDeviceMetricsOverride');
  await sleep(300);
  return { current, minimum };
}
const chartPainted = (page) =>
  cdp.evaluate(`(() => {
    const canvas = document.querySelector('${page} sp-chart canvas');
    return Boolean(canvas && canvas.width > 0 && canvas.height > 0);
  })()`);

// ---------------------------------------------------------------- CPU
await open('cpu');
const info = await cdp.evaluate(`window.__TAURI_INTERNALS__.invoke('get_static_info')`);
const pdhCpu = powershell(`
  $paths = '\\Processor Information(_Total)\\% Processor Time', '\\Processor Information(_Total)\\Processor Frequency'
  $rows = Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples 10 | ForEach-Object {
    $s = $_.CounterSamples
    [pscustomobject]@{
      ts = ([DateTimeOffset]$_.Timestamp).ToUnixTimeMilliseconds()
      usage = ($s | Where-Object { $_.Path -like '*% processor time' }).CookedValue
      mhz = ($s | Where-Object { $_.Path -like '*processor frequency' }).CookedValue
    }
  }
  $p = Get-CimInstance Win32_Processor | Select-Object -First 1
  [pscustomobject]@{ rows = @($rows); name = $p.Name.Trim(); cores = $p.NumberOfCores; logical = $p.NumberOfLogicalProcessors } | ConvertTo-Json -Depth 4`);
const cpuReads = [];
// Más lecturas que muestras de PDH: PowerShell tarda unos segundos en arrancar.
for (let i = 0; i < 16; i++) {
  cpuReads.push(await readFacts('sp-cpu-page'));
  await sleep(1000);
}
const cpuRef = await pdhCpu;
// Se comparan los mismos segundos: solo las muestras de la app que caen entre la
// primera y la última de PDH (cada una mide el segundo anterior a su hora).
const pdhFrom = cpuRef.rows[0].ts - 500;
const pdhTo = cpuRef.rows.at(-1).ts + 500;
const domByTs = new Map();
for (const read of cpuReads) {
  const snapshot = matchedSnapshot(read, expectedCpu);
  if (
    snapshot &&
    !read.facts.usage.startsWith('—') &&
    snapshot.tsMs >= pdhFrom &&
    snapshot.tsMs <= pdhTo
  ) {
    domByTs.set(snapshot.tsMs, parseNumber(read.facts.usage));
  }
}
const domUsage = [...domByTs.values()];
const domSpeed = cpuReads
  .map((r) => r.facts.speed)
  .filter((t) => !t.startsWith('—'))
  .map(parseNumber);
const cpuGrid = await cdp.evaluate(`(() => ({
  cells: document.querySelectorAll('sp-cpu-page .cores__cell').length,
  p: [...document.querySelectorAll('sp-cpu-page .cores__name abbr')].filter((a) => a.textContent.trim() === 'P').length,
  e: [...document.querySelectorAll('sp-cpu-page .cores__name abbr')].filter((a) => a.textContent.trim() === 'E').length,
  model: document.querySelector('[data-testid="cpu-model"]').textContent.trim(),
  temperature: document.querySelector('[data-testid="fact-temperature"] [title="No disponible sin driver"]') !== null,
}))()`);
const maxBase = Math.max(...info.perCoreBaseMhz);
const hybrid = info.perCoreBaseMhz.some((mhz) => mhz < maxBase);
const cpuChart = await chartPainted('sp-cpu-page');
const toggle = await cdp.evaluate(`(async () => {
  const button = document.querySelector('sp-cpu-page [data-window="300000"]');
  button.click();
  await new Promise((r) => setTimeout(r, 300));
  const pressed = button.getAttribute('aria-pressed');
  document.querySelector('sp-cpu-page [data-window="60000"]').click();
  return pressed;
})()`);
const cpuLayout = await layoutAtMinimum('cpu');

const cpu = {
  backendMatches: cpuReads.filter((r) => matchesBackend(r, expectedCpu)).length,
  mismatches: cpuReads
    .filter((r) => !matchesBackend(r, expectedCpu))
    .map((r) => ({ facts: r.facts, expected: r.recent.map(expectedCpu) })),
  usage: {
    samples: domUsage.length,
    dom: mean(domUsage),
    pdh: mean(cpuRef.rows.map((r) => r.usage)),
  },
  speedGHz: { dom: median(domSpeed), pdh: median(cpuRef.rows.map((r) => r.mhz)) / 1000 },
  grid: cpuGrid,
  layout: cpuLayout,
};
const cpuChecks = {
  cpuMatchesBackend: cpu.backendMatches === cpuReads.length,
  // Medias de los mismos ~10 s; en la 3.10 la mediana de la diferencia fue ≤ 2 puntos.
  cpuUsageMatchesPdh: domUsage.length >= 7 && Math.abs(cpu.usage.dom - cpu.usage.pdh) <= 3,
  cpuSpeedMatchesPdh: domSpeed.length >= 8 && Math.abs(cpu.speedGHz.dom - cpu.speedGHz.pdh) <= 0.1,
  cpuModelMatchesWmi: cpuGrid.model === cpuRef.name,
  coresMatchWmi:
    info.logicalCores === cpuRef.logical &&
    info.physicalCores === cpuRef.cores &&
    cpuGrid.cells === cpuRef.logical,
  coreKinds: hybrid
    ? cpuGrid.p + cpuGrid.e === cpuGrid.cells && cpuGrid.p > 0
    : cpuGrid.p + cpuGrid.e === 0,
  temperatureExplained: cpuGrid.temperature,
  cpuChartPainted: cpuChart,
  windowToggle: toggle === 'true',
};

// ---------------------------------------------------------------- Memoria
await open('memory');
// Calentamiento: la primera llamada a Get-Counter y a CIM carga módulos y mueve memoria.
const memoryScript = `
  $set = Get-Counter '\\Memory\\Available Bytes', '\\Memory\\Committed Bytes', '\\Memory\\Commit Limit'
  $c = $set.CounterSamples
  $get = { param($name) [double](($c | Where-Object { $_.Path -like "*\\$name" }).CookedValue) }
  $pf = @(Get-CimInstance Win32_PageFileUsage)
  [pscustomobject]@{
    ts = ([DateTimeOffset]$set.Timestamp).ToUnixTimeMilliseconds()
    total = [double](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    available = & $get 'available bytes'
    commit = & $get 'committed bytes'
    limit = & $get 'commit limit'
    pagefileUsedMB = ($pf | Measure-Object CurrentUsage -Sum).Sum
    pagefileTotalMB = ($pf | Measure-Object AllocatedBaseSize -Sum).Sum
  } | ConvertTo-Json`;
await powershell(memoryScript);
const memoryRounds = [];
for (let i = 0; i < 5; i++) {
  // PowerShell tarda en arrancar y la memoria se mueve mientras tanto: se lee el
  // DOM varias veces y se compara la lectura más cercana a la de PDH.
  let finished = false;
  const pending = powershell(memoryScript).finally(() => (finished = true));
  const reads = [];
  while (!finished) {
    reads.push(await readFacts('sp-memory-page'));
    await sleep(250);
  }
  const ref = await pending;
  const distance = (r) => Math.abs((matchedSnapshot(r, expectedMemory)?.tsMs ?? Infinity) - ref.ts);
  const read = reads.reduce((best, r) => (distance(r) < distance(best) ? r : best));
  const dom = read.facts;
  const [commitUsed, commitLimit] = dom.commit.split(' de ').map(parseBytes);
  const [pagefileUsed, pagefileTotal] = dom.pagefile.split(' de ').map(parseBytes);
  // Redondeo de la interfaz a 0,1 GB (± 0,05 GB) más lo que cambia entre dos lecturas.
  const round = 0.05 * GIB;
  const diff = {
    total: Math.abs(parseBytes(dom.total) - ref.total),
    available: Math.abs(parseBytes(dom.available) - ref.available),
    used: Math.abs(parseBytes(dom.used) - (ref.total - ref.available)),
    commit: Math.abs(commitUsed - ref.commit),
    limit: Math.abs(commitLimit - ref.limit),
    pagefileUsed: Math.abs(pagefileUsed - ref.pagefileUsedMB * MIB),
    pagefileTotal: Math.abs(pagefileTotal - ref.pagefileTotalMB * MIB),
  };
  const tolerance = {
    total: round + MIB,
    available: round + 256 * MIB,
    used: round + 256 * MIB,
    commit: round + 256 * MIB,
    limit: round + MIB,
    // Por debajo de 1 GB se muestra en MB con un decimal.
    pagefileUsed: 0.05 * (pagefileUsed < GIB ? MIB : GIB) + 64 * MIB,
    pagefileTotal: round + MIB,
  };
  const failed = Object.keys(diff).filter((key) => diff[key] > tolerance[key]);
  memoryRounds.push({
    backend: reads.every((r) => matchesBackend(r, expectedMemory)),
    offsetMs: distance(read),
    diffMB: Object.fromEntries(Object.entries(diff).map(([k, v]) => [k, Math.round(v / MIB)])),
    failed,
  });
  await sleep(500);
}
const memoryChart = await chartPainted('sp-memory-page');
const note = await cdp.evaluate(
  `document.querySelector('[data-testid="memory-note"]')?.textContent.includes('lista modificada')`,
);
const memoryLayout = await layoutAtMinimum('memory');

const memoryChecks = {
  memoryMatchesBackend: memoryRounds.every((r) => r.backend),
  memoryMatchesWindows: memoryRounds.every((r) => r.failed.length === 0),
  memoryChartPainted: memoryChart,
  taskManagerNote: note === true,
};

const layoutChecks = {
  nothingOverflows: [cpuLayout, memoryLayout].every(
    (l) => l.current.length === 0 && l.minimum.length === 0,
  ),
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const checks = { ...cpuChecks, ...memoryChecks, ...layoutChecks };
const ok = Object.values(checks).every(Boolean);
console.log(
  JSON.stringify(
    {
      cpu,
      memory: { rounds: memoryRounds, layout: memoryLayout },
      consoleErrors: cdp.consoleErrors,
      checks,
      ok,
    },
    null,
    2,
  ),
);
cdp.close();
process.exit(ok ? 0 : 1);
