// Verifica en la ventana real que un volumen extraíble aparece y desaparece en
// la vista Almacenamiento sin recargar la página (criterio de la tarea 3.6).
// Necesita a una persona: conectar un pendrive cuando el script lo pida y
// quitarlo después.
//
// Comprueba:
// - el volumen nuevo aparece como «Extraíble», con capacidad y libre como WMI
//   Win32_LogicalDisk;
// - se puede elegir y el gráfico pasa a ser el suyo;
// - al quitarlo desaparece, se vuelve a elegir otro volumen y el gráfico sigue;
// - la página nunca se recargó (una marca puesta al empezar sigue ahí) y el
//   stream es el mismo.
//
// Uso: node scripts/verify-removable.mjs <puerto> [--minutes N]   (por defecto 10 por paso)
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const minutesArg = process.argv.indexOf('--minutes');
const minutes = minutesArg > 0 ? Number(process.argv[minutesArg + 1]) : 10;
const MIB = 1024 ** 2;

const cdp = await connect(port);
const link = `document.querySelector('.sidebar__link[href="/storage"]')`;
for (let i = 0; i < 60 && !(await cdp.evaluate(`Boolean(${link})`)); i++) await sleep(500);
await cdp.evaluate(`${link}.click()`);
await sleep(1500);

const state = () =>
  cdp.evaluate(`(() => {
    const text = (el) => el?.textContent.replaceAll('\\u00a0', ' ').replace(/\\s+/g, ' ').trim() ?? null;
    return {
      marker: window.__spNoReload === true,
      streamId: document.querySelector('sp-shell')?.dataset.streamId ?? null,
      volumes: [...document.querySelectorAll('[data-testid^="volume-"]')].map((card) => ({
        id: card.dataset.testid.slice(7),
        pressed: card.getAttribute('aria-pressed') === 'true',
        caption: text(card.querySelector('.sp-caption')),
        capacity: text(card.querySelector('[data-field="capacity"]')),
      })),
      chartTitle: text(document.querySelector('#storage-activity')),
    };
  })()`);

/** Espera hasta que `test(estado)` sea cierto, o se acabe el tiempo. */
async function waitFor(test, message) {
  console.error(message);
  const deadline = Date.now() + minutes * 60_000;
  while (Date.now() < deadline) {
    const current = await state();
    if (test(current)) return current;
    await sleep(1000);
  }
  return null;
}

await cdp.evaluate('window.__spNoReload = true');
const start = await state();
const known = new Set(start.volumes.map((v) => v.id));

const plugged = await waitFor(
  (s) => s.volumes.some((v) => !known.has(v.id)),
  `>>> Conecta el pendrive ahora (hasta ${minutes} min).`,
);
const usb = plugged?.volumes.find((v) => !known.has(v.id)) ?? null;

let wmi = null;
let chosen = null;
if (usb) {
  await sleep(3000); // Deja pasar unas muestras: la primera va sin velocidades.
  const { stdout } = await promisify(execFile)('powershell', [
    '-NoProfile',
    '-Command',
    `Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='${usb.id}'" | Select-Object DriveType, Size, FreeSpace | ConvertTo-Json`,
  ]);
  wmi = JSON.parse(stdout);
  await cdp.evaluate(`document.querySelector('[data-testid="volume-${usb.id}"]').click()`);
  await sleep(1500);
  chosen = await state();
}

const parseAmount = (text) => {
  const match = text?.match(/([\d.,]+)\s*(B|KB|MB|GB|TB)/);
  if (!match) return null;
  const number = Number(match[1].replace(/\./g, '').replace(',', '.'));
  return number * 1024 ** ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(match[2]);
};
const usbCard = chosen?.volumes.find((v) => v.id === usb?.id);
const [free, total] = usbCard?.capacity?.split(' libres de ').map(parseAmount) ?? [];
const capacityDiffMB =
  wmi && free != null && total != null
    ? {
        free: Math.round(Math.abs(free - wmi.FreeSpace) / MIB),
        total: Math.round(Math.abs(total - wmi.Size) / MIB),
      }
    : null;

const removed = usb
  ? await waitFor(
      (s) => !s.volumes.some((v) => v.id === usb.id),
      `>>> Ahora quita el pendrive ${usb.id} (hasta ${minutes} min).`,
    )
  : null;
await sleep(2000);
const end = await state();

// Capacidad con un decimal en GB o MB (± 0,05 de la unidad) + 64 MB de margen.
const capacityOk =
  capacityDiffMB !== null &&
  capacityDiffMB.total <= 0.05 * 1024 + 1 &&
  capacityDiffMB.free <= 0.05 * 1024 + 64;
const checks = {
  appeared: usb !== null,
  removableKind: usbCard?.caption?.startsWith('Extraíble') === true && wmi?.DriveType === 2,
  capacityMatchesWmi: capacityOk,
  canBeChosen: usbCard?.pressed === true && chosen?.chartTitle === `Actividad de ${usb?.id}`,
  disappeared: removed !== null,
  anotherVolumeChosen:
    end.volumes.length > 0 &&
    end.volumes.filter((v) => v.pressed).length === 1 &&
    end.chartTitle === `Actividad de ${end.volumes.find((v) => v.pressed)?.id}`,
  neverReloaded: end.marker === true,
  sameStream: end.streamId === start.streamId,
  noConsoleErrors: cdp.consoleErrors.length === 0,
};
const ok = Object.values(checks).every(Boolean);
console.log(
  JSON.stringify(
    {
      usb: usb && { id: usb.id, caption: usbCard?.caption, capacity: usbCard?.capacity },
      capacityDiffMB,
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
