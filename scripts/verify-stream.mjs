// Verifica en la ventana real el puente de telemetría (tareas 3.11 y 3.3):
// - `get_static_info` responde (modelo de CPU en la vista general);
// - llegan snapshots reales por el Channel a ~1 Hz (unos 3 en 3 s), con datos;
// - con --reloads N, recarga la página N veces y comprueba después de cada una
//   que el stream de la página anterior ya está cerrado (`unsubscribe` de su
//   id devuelve false) y que solo queda uno activo: el de la página nueva;
//   además, que el historial se precarga (más muestras que snapshots recibidos);
// - la vista Procesos abre su propio stream, recibe la lista y lo cierra al
//   salir, también si se entra y se sale varias veces sin esperar.
//
// Uso: node scripts/verify-stream.mjs <puerto> [--reloads N]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const reloadsArg = process.argv.indexOf('--reloads');
const reloads = reloadsArg > 0 ? Number(process.argv[reloadsArg + 1]) : 0;

const cdp = await connect(port);

const text = (id) => `document.querySelector('[data-testid="${id}"]')?.textContent?.trim() ?? null`;

/** Estado del stream, en atributos `data-*` del shell. */
const shellData = (key) => `document.querySelector('sp-shell')?.dataset.${key} ?? null`;

const read = async () =>
  JSON.parse(
    await cdp.evaluate(`JSON.stringify({
      url: location.href,
      facts: document.querySelector('sp-overview-page dl')?.textContent ?? null,
      cpu: document.querySelector('[data-testid="card-cpu"] .sp-value')?.textContent.trim() ?? null,
      received: ${shellData('received')},
      samples: ${shellData('samples')},
      streamId: ${shellData('streamId')},
      error: ${text('overview-error')},
    })`),
  );

/** `unsubscribe(id)` desde la página: true si el stream seguía abierto. */
const unsubscribe = (id) =>
  cdp.evaluate(`window.__TAURI_INTERNALS__.invoke('unsubscribe', { id: ${Number(id)} })`);

/** Mide cuántos snapshots llegan en 3 segundos. */
async function measure() {
  let first;
  for (let i = 0; i < 30; i++) {
    first = await read();
    if (first.error || (/^\d+$/.test(first.streamId ?? '') && Number(first.received) > 0)) break;
    await sleep(500);
  }
  await sleep(3000);
  const second = await read();
  const delta = Number(second.received) - Number(first.received);
  const ok =
    !first.error &&
    second.facts?.includes(cpuModel) &&
    /^\d+$/.test(first.streamId ?? '') &&
    /%$/.test(second.cpu ?? '') &&
    delta >= 2 &&
    delta <= 4;
  delete second.facts;
  return { ...second, receivedIn3s: delta, ok };
}

const { cpuModel } = await cdp.evaluate(`window.__TAURI_INTERNALS__.invoke('get_static_info')`);
const results = [await measure()];
for (let i = 0; i < reloads; i++) {
  const previousId = results.at(-1).streamId;
  await cdp.send('Page.reload');
  await sleep(1500);
  const result = await measure();
  // El stream de la página anterior debe estar cerrado ya: si no, se acumularían
  // uno por recarga (Channel::send sigue dando Ok sin receptor).
  result.previousStillOpen = await unsubscribe(previousId);
  result.preloaded = Number(result.samples) > Number(result.received);
  result.ok &&=
    result.streamId !== previousId && result.previousStillOpen === false && result.preloaded;
  results.push(result);
}

// Vista Procesos: su stream vive lo mismo que la vista.
const goTo = (path) =>
  cdp.evaluate(`document.querySelector('.sidebar__link[href="${path}"]').click()`);
const processData = (key) =>
  cdp.evaluate(`document.querySelector('sp-processes-page')?.dataset.${key} ?? null`);
const processCount = async () => Number(await processData('count'));

await goTo('/processes');
for (let i = 0; i < 20 && !((await processCount()) > 0); i++) await sleep(500);
const processes = {
  count: await processCount(),
  streamId: await processData('streamId'),
};
await goTo('/overview');
await sleep(500);
processes.stillOpenAfterLeaving = await unsubscribe(processes.streamId);

// Entrar y salir sin esperar a que el backend responda.
const rapidVisits = 5;
for (let i = 0; i < rapidVisits; i++) {
  await goTo('/processes');
  await goTo('/overview');
}
await sleep(1000);
processes.leaked = [];
for (let i = 1; i <= rapidVisits; i++) {
  const id = Number(processes.streamId) + i;
  if (await unsubscribe(id)) processes.leaked.push(id);
}
processes.ok =
  processes.count > 0 &&
  /^\d+$/.test(processes.streamId ?? '') &&
  processes.stillOpenAfterLeaving === false &&
  processes.leaked.length === 0;

// El stream actual sí está abierto: cerrarlo devuelve true, y la segunda vez false.
const current = results.at(-1).streamId;
const currentOpen = await unsubscribe(current);
const currentClosedTwice = await unsubscribe(current);
// Esa comprobación deja la página sin datos en vivo: se recarga para que abra un
// stream nuevo y los scripts que vengan después encuentren la app como estaba.
await cdp.evaluate('location.reload()');
await sleep(3000);

const ok =
  results.every((r) => r.ok) &&
  processes.ok &&
  currentOpen === true &&
  currentClosedTwice === false &&
  cdp.consoleErrors.length === 0;
console.log(
  JSON.stringify(
    { results, processes, currentOpen, currentClosedTwice, consoleErrors: cdp.consoleErrors, ok },
    null,
    2,
  ),
);
cdp.close();
process.exit(ok ? 0 : 1);
