// Verifica en la ventana real las vistas Almacenamiento y Red (tarea 3.6):
// - cada cifra coincide con el último snapshot del backend (`get_recent`), con
//   un formateador independiente del de la app;
// - y con las mismas fuentes de Windows que usan disk-compare.ps1 y
//   network-compare.ps1:
//     Almacenamiento  WMI Win32_LogicalDisk (volúmenes, etiqueta, capacidad y
//                     libre); PDH \LogicalDisk(<id>)\Disk Read|Write Bytes/sec
//                     mientras escribe 512 MB en %TEMP% (y los borra)
//     Red             Get-NetAdapter (interfaces de hardware activas, nombre y
//                     adaptador); Get-NetAdapterStatistics (totales); PDH
//                     \Network Interface(<adaptador>)\Bytes Received|Sent/sec
//                     mientras hace pings grandes al router de la ruta por
//                     defecto (sin salir de la red local)
// - el gráfico pinta y nada se desborda en la ventana mínima (960 × 600).
//
// Uso: node scripts/verify-storage-network.mjs <puerto> [--screenshots <carpeta>]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile, spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { open as openFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, parse } from 'node:path';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const shotsArg = process.argv.indexOf('--screenshots');
const shotsDir = shotsArg > 0 ? process.argv[shotsArg + 1] : null;
const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

async function powershell(script) {
  const { stdout } = await promisify(execFile)(
    'powershell',
    ['-NoProfile', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`],
    { maxBuffer: 1 << 20 },
  );
  return JSON.parse(stdout);
}
const asArray = (value) => (Array.isArray(value) ? value : value == null ? [] : [value]);

const cdp = await connect(port);
const open = async (path) => {
  // La página puede estar aún cargando cuando CDP conecta.
  const link = `document.querySelector('.sidebar__link[href="/${path}"]')`;
  for (let i = 0; i < 60 && !(await cdp.evaluate(`Boolean(${link})`)); i++) await sleep(500);
  await cdp.evaluate(`${link}.click()`);
  await sleep(1500);
};

/** Tarjetas de la vista y, después, el backend (así lo que se ve ya está en el ring buffer). */
const readCards = (prefix) =>
  cdp.evaluate(`(async () => {
    const text = (el) => el?.textContent.replaceAll('\\u00a0', ' ').replace(/\\s+/g, ' ').trim() ?? null;
    const cards = Object.fromEntries([...document.querySelectorAll('[data-testid^="${prefix}-"]')]
      .map((card) => [card.dataset.testid.slice(${prefix.length + 1}), {
        name: text(card.querySelector('.device__name')),
        caption: text(card.querySelector('.sp-caption')),
        fields: Object.fromEntries([...card.querySelectorAll('[data-field]')]
          .map((el) => [el.dataset.field, text(el)])),
      }]));
    const recent = await window.__TAURI_INTERNALS__.invoke('get_recent');
    return { cards, recent: recent.slice(-3) };
  })()`);

// Formato independiente del de la app, para no validarla consigo misma.
const fixed = (value, digits) =>
  new Intl.NumberFormat('es', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
function scaled(value, base, units, wholeFirst) {
  let unit = 0;
  while (
    unit < units.length - 1 &&
    Number(value.toFixed(unit === 0 && wholeFirst ? 0 : 1)) >= base
  ) {
    value /= base;
    unit++;
  }
  return `${unit === 0 && wholeFirst ? Math.round(value) : fixed(value, 1)} ${units[unit]}`;
}
const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];
const bytes = (value) => (value === null ? '—' : scaled(value, 1024, BYTE_UNITS, true));
const rate = (value) => (value === null ? '—' : `${bytes(value)}/s`);
const bits = (value) =>
  value === null ? '—' : scaled((value * 8) / 1000, 1000, ['Kbps', 'Mbps', 'Gbps'], false);

/** «12,3 GB» o «4,0 MB/s» → bytes; «8,0 Mbps» → bytes/s. */
function parseAmount(text) {
  const match = text.match(/([\d.,]+)\s*(B|KB|MB|GB|TB|Kbps|Mbps|Gbps)/);
  if (!match) return null;
  const number = Number(match[1].replace(/\./g, '').replace(',', '.'));
  const bitUnit = ['Kbps', 'Mbps', 'Gbps'].indexOf(match[2]);
  if (bitUnit >= 0) return (number * 1000 ** (bitUnit + 1)) / 8;
  return number * 1024 ** BYTE_UNITS.indexOf(match[2]);
}
/** Error de redondeo de un valor mostrado con un decimal en su unidad. */
const roundingOf = (text) => {
  const unit = text.match(/(KB|MB|GB|TB)/)?.[1];
  return unit ? 0.05 * 1024 ** BYTE_UNITS.indexOf(unit) : 0.5;
};
const sum = (values) => values.reduce((a, b) => a + b, 0);

/** La muestra del backend de la que salen todas las tarjetas. */
function matchedSnapshot({ cards, recent }, list, expected) {
  return recent.find((snapshot) => {
    const items = list(snapshot);
    return (
      items.length === Object.keys(cards).length &&
      items.every((item) => {
        const card = cards[item.id];
        return (
          card &&
          Object.entries(expected(item)).every(([field, want]) => card.fields[field] === want)
        );
      })
    );
  });
}
const expectedVolume = (disk) => ({ read: rate(disk.readBps), write: rate(disk.writeBps) });
const expectedInterface = (net) => ({
  rx: bits(net.rxBps),
  tx: bits(net.txBps),
  received: bytes(net.rxTotalBytes),
  sent: bytes(net.txTotalBytes),
});

const overflow = () =>
  cdp.evaluate(`[...document.querySelectorAll('.content, .device, .device__line, .sp-subtitle, dd')]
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

/** Lee las tarjetas cada segundo hasta que termine `pending`. */
async function readWhile(pending, prefix) {
  let finished = false;
  const done = pending.finally(() => (finished = true));
  const reads = [];
  while (!finished) {
    reads.push(await readCards(prefix));
    await sleep(1000);
  }
  return { reads, result: await done };
}

// ---------------------------------------------------------------- Almacenamiento
await open('storage');
const volumeId = parse(tmpdir()).root.replace(/\\$/, '').toUpperCase();
const wmiDisks = asArray(
  await powershell(`@(Get-CimInstance Win32_LogicalDisk | Where-Object { $_.DriveType -in 2, 3 } |
    Select-Object DeviceID, VolumeName, FileSystem, Size, FreeSpace) | ConvertTo-Json`),
);
const before = await readCards('volume');
const capacity = wmiDisks.map((wmi) => {
  const card = before.cards[wmi.DeviceID];
  if (!card) return { id: wmi.DeviceID, ok: false, reason: 'no está en la vista' };
  const [free, total] = card.fields.capacity.split(' libres de ').map(parseAmount);
  const totalText = card.fields.capacity.split(' libres de ')[1];
  const diff = { free: Math.abs(free - wmi.FreeSpace), total: Math.abs(total - wmi.Size) };
  const name = wmi.VolumeName ? `${wmi.DeviceID} ${wmi.VolumeName}` : wmi.DeviceID;
  return {
    id: wmi.DeviceID,
    diffMB: { free: Math.round(diff.free / MIB), total: Math.round(diff.total / MIB) },
    // El libre cambia mientras tanto: redondeo + 256 MB; la capacidad, solo redondeo.
    ok:
      card.name === name &&
      card.caption.includes(wmi.FileSystem) &&
      diff.free <= roundingOf(card.fields.capacity) + 256 * MIB &&
      diff.total <= roundingOf(totalText) + MIB,
  };
});

// Actividad: 512 MB escritos en %TEMP% mientras PDH muestrea el mismo volumen.
const pdhDisk = powershell(`
  $paths = '\\LogicalDisk(${volumeId})\\Disk Read Bytes/sec', '\\LogicalDisk(${volumeId})\\Disk Write Bytes/sec'
  @(Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples 12 | ForEach-Object {
    $s = $_.CounterSamples
    [pscustomobject]@{
      ts = ([DateTimeOffset]$_.Timestamp).ToUnixTimeMilliseconds()
      read = ($s | Where-Object { $_.Path -like '*disk read bytes/sec' }).CookedValue
      write = ($s | Where-Object { $_.Path -like '*disk write bytes/sec' }).CookedValue
    }
  }) | ConvertTo-Json`);
const file = join(tmpdir(), `systempulse-verify-${process.pid}.bin`);
const writer = (async () => {
  await sleep(2500); // PowerShell tarda en arrancar.
  const handle = await openFile(file, 'w');
  const chunk = Buffer.alloc(16 * MIB, 1);
  try {
    for (let i = 0; i < 32; i++) {
      await handle.write(chunk);
      await handle.datasync();
      await sleep(150);
    }
  } finally {
    await handle.close();
  }
})();
const { reads: diskReads, result: diskRows } = await readWhile(
  Promise.all([pdhDisk, writer]).then(([rows]) => asArray(rows)),
  'volume',
);
await rm(file, { force: true });

const diskMatches = diskReads.map((read) => matchedSnapshot(read, (s) => s.disks, expectedVolume));
const from = diskRows[0].ts - 500;
const to = diskRows.at(-1).ts + 500;
const domDisk = new Map();
diskReads.forEach((read, i) => {
  const snapshot = diskMatches[i];
  const card = read.cards[volumeId];
  if (snapshot && card && snapshot.tsMs >= from && snapshot.tsMs <= to) {
    domDisk.set(snapshot.tsMs, {
      read: parseAmount(card.fields.read) ?? 0,
      write: parseAmount(card.fields.write) ?? 0,
    });
  }
});
/** Media en MB/s: las dos fuentes no siempre tienen el mismo número de muestras. */
const meanMB = (values) => sum(values) / Math.max(values.length, 1) / MIB;
/** Filas de PDH de los mismos segundos que las lecturas de la app (por su `tsMs`). */
const sameSeconds = (rows, domTimes) => {
  const first = Math.min(...domTimes) - 500;
  const last = Math.max(...domTimes) + 500;
  return rows.filter((row) => row.ts >= first && row.ts <= last);
};
const diskPdh = sameSeconds(diskRows, [...domDisk.keys()]);
const diskActivity = {
  samples: domDisk.size,
  writtenMB: sum([...domDisk.values()].map((v) => v.write)) / MIB,
  writeMBps: {
    dom: meanMB([...domDisk.values()].map((v) => v.write)),
    pdh: meanMB(diskPdh.map((r) => r.write)),
  },
  readMBps: {
    dom: meanMB([...domDisk.values()].map((v) => v.read)),
    pdh: meanMB(diskPdh.map((r) => r.read)),
  },
};
// Mismos ~12 s, desfasados hasta 1 s en cada borde: 15 % + 1 MB/s.
const near = ({ dom, pdh }) => Math.abs(dom - pdh) <= 0.15 * Math.max(dom, pdh) + 1;
const storageChart = await chartPainted('sp-storage-page');
const storageLayout = await layoutAtMinimum('storage');

const storageChecks = {
  volumesMatchWmi:
    Object.keys(before.cards).sort().join() ===
    wmiDisks
      .map((d) => d.DeviceID)
      .sort()
      .join(),
  capacityMatchesWmi: capacity.every((c) => c.ok),
  storageMatchesBackend: diskMatches.every(Boolean),
  writesSeen: diskActivity.writtenMB >= 256,
  writeMatchesPdh: domDisk.size >= 8 && near(diskActivity.writeMBps),
  readMatchesPdh: domDisk.size >= 8 && near(diskActivity.readMBps),
  storageChartPainted: storageChart,
};

// ---------------------------------------------------------------- Red
await open('network');
const adapters = asArray(
  await powershell(`@(Get-NetAdapter -IncludeHidden | Where-Object { $_.HardwareInterface -and $_.Status -eq 'Up' } |
    Select-Object Name, InterfaceDescription, @{ n = 'Guid'; e = { $_.InterfaceGuid.Trim('{}').ToLower() } }) | ConvertTo-Json`),
);
const gateway = await powershell(
  `(Get-NetRoute -DestinationPrefix 0.0.0.0/0 -ErrorAction SilentlyContinue | Sort-Object RouteMetric | Select-Object -First 1).NextHop | ConvertTo-Json`,
);
const statsScript = `@(Get-NetAdapterStatistics -IncludeHidden | ForEach-Object {
    [pscustomobject]@{ Name = $_.Name; rx = [double]$_.ReceivedBytes; tx = [double]$_.SentBytes }
  }) | ConvertTo-Json`;
const netBefore = await readCards('interface');
const stats0 = asArray(await powershell(statsScript));
const totals = adapters.map((adapter) => {
  const card = netBefore.cards[adapter.Guid];
  const stat = stats0.find((s) => s.Name === adapter.Name);
  if (!card || !stat) return { name: adapter.Name, ok: false };
  const diff = {
    rx: Math.abs(parseAmount(card.fields.received) - stat.rx),
    tx: Math.abs(parseAmount(card.fields.sent) - stat.tx),
  };
  return {
    name: adapter.Name,
    diffMB: { rx: Math.round(diff.rx / MIB), tx: Math.round(diff.tx / MIB) },
    ok:
      card.fields.name === adapter.Name &&
      card.fields.adapter === adapter.InterfaceDescription &&
      diff.rx <= roundingOf(card.fields.received) + 4 * MIB &&
      diff.tx <= roundingOf(card.fields.sent) + 4 * MIB,
  };
});

// Velocidad: pings grandes al router mientras PDH muestrea la interfaz de la ruta
// por defecto (la que lleva ese tráfico), como network-compare.ps1.
const pings = gateway
  ? Array.from({ length: 8 }, () =>
      spawn('ping', ['-n', '16', '-l', '65000', gateway], { stdio: 'ignore' }),
    )
  : [];
const pdhNet = gateway
  ? powershell(`
  $route = Get-NetRoute -DestinationPrefix 0.0.0.0/0 | Sort-Object RouteMetric | Select-Object -First 1
  $adapter = Get-NetAdapter -IncludeHidden | Where-Object { $_.ifIndex -eq $route.ifIndex }
  $pdh = $adapter.InterfaceDescription.Replace('(', '[').Replace(')', ']').Replace('#', '_').Replace('/', '_').Replace('\\', '_')
  $paths = "\\Network Interface($pdh)\\Bytes Received/sec", "\\Network Interface($pdh)\\Bytes Sent/sec"
  $rows = @(Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples 10 | ForEach-Object {
    $s = $_.CounterSamples
    [pscustomobject]@{
      ts = ([DateTimeOffset]$_.Timestamp).ToUnixTimeMilliseconds()
      rx = ($s | Where-Object { $_.Path -like '*bytes received/sec' }).CookedValue
      tx = ($s | Where-Object { $_.Path -like '*bytes sent/sec' }).CookedValue
    }
  })
  [pscustomobject]@{ guid = $adapter.InterfaceGuid.Trim('{}').ToLower(); rows = $rows } | ConvertTo-Json -Depth 4`)
  : Promise.resolve(null);
const { reads: netReads, result: pdhRate } = await readWhile(pdhNet, 'interface');
for (const ping of pings) ping.kill();

const netMatches = netReads.map((read) =>
  matchedSnapshot(read, (s) => s.networks, expectedInterface),
);
let rates = null;
if (pdhRate) {
  const rows = asArray(pdhRate.rows);
  const first = rows[0].ts - 500;
  const last = rows.at(-1).ts + 500;
  const dom = new Map();
  netReads.forEach((read, i) => {
    const snapshot = netMatches[i];
    const card = read.cards[pdhRate.guid];
    if (snapshot && card && snapshot.tsMs >= first && snapshot.tsMs <= last) {
      dom.set(snapshot.tsMs, {
        rx: parseAmount(card.fields.rx) ?? 0,
        tx: parseAmount(card.fields.tx) ?? 0,
      });
    }
  });
  const pdhRows = sameSeconds(rows, [...dom.keys()]);
  rates = {
    samples: dom.size,
    rxMBps: {
      dom: meanMB([...dom.values()].map((v) => v.rx)),
      pdh: meanMB(pdhRows.map((r) => r.rx)),
    },
    txMBps: {
      dom: meanMB([...dom.values()].map((v) => v.tx)),
      pdh: meanMB(pdhRows.map((r) => r.tx)),
    },
  };
  // Medias de los mismos ~10 s, desfasadas hasta 1 s: 15 % + 50 KB/s.
  const close = ({ dom: x, pdh: y }) => Math.abs(x - y) <= 0.15 * Math.max(x, y) + 0.05;
  rates.ok = dom.size >= 7 && rates.rxMBps.dom >= 0.1 && close(rates.rxMBps) && close(rates.txMBps);
}
const networkChart = adapters.length ? await chartPainted('sp-network-page') : true;
const networkLayout = await layoutAtMinimum('network');

const networkChecks = {
  interfacesMatchGetNetAdapter:
    Object.keys(netBefore.cards).sort().join() ===
    adapters
      .map((a) => a.Guid)
      .sort()
      .join(),
  namesAndTotalsMatch: totals.every((t) => t.ok),
  networkMatchesBackend: netMatches.every(Boolean),
  ratesMatchPdh: rates?.ok === true,
  networkChartPainted: networkChart,
};

const checks = {
  ...storageChecks,
  ...networkChecks,
  nothingOverflows: [storageLayout, networkLayout].every(
    (l) => l.current.length === 0 && l.minimum.length === 0,
  ),
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const ok = Object.values(checks).every(Boolean);
// No se imprimen la IP del router ni los GUID: la salida puede acabar en un informe.
console.log(
  JSON.stringify(
    {
      storage: { capacity, activity: diskActivity, layout: storageLayout },
      network: {
        totals,
        rates,
        gatewayFound: gateway !== null,
        layout: networkLayout,
      },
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
