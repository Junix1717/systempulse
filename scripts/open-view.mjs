// Abre una vista de la app desde fuera, por CDP, como si se pulsara en la barra
// lateral. Lo usa measure-consumption.ps1 -View para medir otra vista que la
// general (por ejemplo, una con gráficos de ECharts).
//
// Uso: node scripts/open-view.mjs <puerto> <ruta>   (ruta: cpu, memory…)
// Sale con código 0 si la vista quedó abierta.
import { connect, sleep } from './cdp.mjs';

const [port = '9222', view] = process.argv.slice(2);
if (!view) {
  console.error('Uso: node scripts/open-view.mjs <puerto> <ruta>');
  process.exit(2);
}

const cdp = await connect(port);
const link = `document.querySelector('.sidebar__link[href="/${view}"]')`;
// La página puede estar aún cargando cuando CDP conecta.
for (let i = 0; i < 60 && !(await cdp.evaluate(`Boolean(${link})`)); i++) await sleep(500);
await cdp.evaluate(`${link}?.click()`);
await sleep(1000);
const path = await cdp.evaluate('location.pathname');
cdp.close();
console.log(`Vista abierta: ${path}`);
process.exit(path === `/${view}` ? 0 : 1);
