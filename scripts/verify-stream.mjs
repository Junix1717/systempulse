// Verifica en la ventana real el puente de telemetría (tarea 3.11):
// - `get_static_info` responde (modelo de CPU en la página);
// - llegan snapshots reales por el Channel a ~1 Hz (unos 3 en 3 s), con datos;
// - con --reloads N, recarga la página N veces y comprueba después de cada una
//   que el stream de la página anterior ya está cerrado (`unsubscribe` de su
//   id devuelve false) y que solo queda uno activo: el de la página nueva.
//
// Uso: node scripts/verify-stream.mjs <puerto> [--reloads N]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const reloadsArg = process.argv.indexOf('--reloads');
const reloads = reloadsArg > 0 ? Number(process.argv[reloadsArg + 1]) : 0;

const cdp = await connect(port);

const text = (id) => `document.querySelector('[data-testid="${id}"]')?.textContent?.trim() ?? null`;

const read = async () =>
  JSON.parse(
    await cdp.evaluate(`JSON.stringify({
      url: location.href,
      cpuModel: ${text('probe-cpu-model')},
      cpu: ${text('probe-cpu')},
      received: ${text('probe-received')},
      streamId: ${text('probe-stream-id')},
      error: ${text('probe-error')},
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
    Boolean(first.cpuModel) &&
    /^\d+$/.test(first.streamId ?? '') &&
    /%$/.test(second.cpu ?? '') &&
    delta >= 2 &&
    delta <= 4;
  return { ...second, receivedIn3s: delta, ok };
}

const results = [await measure()];
for (let i = 0; i < reloads; i++) {
  const previousId = results.at(-1).streamId;
  await cdp.send('Page.reload');
  await sleep(1500);
  const result = await measure();
  // El stream de la página anterior debe estar cerrado ya: si no, se acumularían
  // uno por recarga (Channel::send sigue dando Ok sin receptor).
  result.previousStillOpen = await unsubscribe(previousId);
  result.ok &&= result.streamId !== previousId && result.previousStillOpen === false;
  results.push(result);
}

// El stream actual sí está abierto: cerrarlo devuelve true, y la segunda vez false.
const current = results.at(-1).streamId;
const currentOpen = await unsubscribe(current);
const currentClosedTwice = await unsubscribe(current);

const ok =
  results.every((r) => r.ok) &&
  currentOpen === true &&
  currentClosedTwice === false &&
  cdp.consoleErrors.length === 0;
console.log(
  JSON.stringify(
    { results, currentOpen, currentClosedTwice, consoleErrors: cdp.consoleErrors, ok },
    null,
    2,
  ),
);
cdp.close();
process.exit(ok ? 0 : 1);
