// Verifica en la ventana real (tarea 1.7) que `ping` responde y que el contador
// del heartbeat avanza ~1 por segundo. Con --reloads N, además recarga la página
// N veces y comprueba que el heartbeat sigue funcionando después.
//
// Uso: node scripts/verify-heartbeat.mjs <puerto> [--reloads N]
// Sale con código 0 si todo es correcto. Ver docs/TESTING.md.
import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const reloadsArg = process.argv.indexOf('--reloads');
const reloads = reloadsArg > 0 ? Number(process.argv[reloadsArg + 1]) : 0;

const cdp = await connect(port);

const read = async () =>
  JSON.parse(
    await cdp.evaluate(`JSON.stringify({
      url: location.href,
      pong: document.querySelector('[data-testid="probe-pong"]')?.textContent?.trim() ?? null,
      tick: document.querySelector('[data-testid="probe-tick"]')?.textContent?.trim() ?? null,
      error: document.querySelector('[data-testid="probe-error"]')?.textContent?.trim() ?? null,
    })`),
  );

/** Mide cuánto avanza el contador en 3 segundos. */
async function measure() {
  let first;
  for (let i = 0; i < 30; i++) {
    first = await read();
    if (first.error || /^\d+$/.test(first.tick ?? '')) break;
    await sleep(500);
  }
  await sleep(3000);
  const second = await read();
  const delta = Number(second.tick) - Number(first.tick);
  const ok = !first.error && Boolean(first.pong?.startsWith('pong')) && delta >= 2 && delta <= 4;
  return { url: first.url, pong: first.pong, error: first.error, tickDelta: delta, ok };
}

const results = [await measure()];
for (let i = 0; i < reloads; i++) {
  await cdp.send('Page.reload');
  await sleep(1500);
  results.push(await measure());
}

const ok = results.every((r) => r.ok) && cdp.consoleErrors.length === 0;
console.log(JSON.stringify({ results, consoleErrors: cdp.consoleErrors, ok }, null, 2));
cdp.close();
process.exit(ok ? 0 : 1);
