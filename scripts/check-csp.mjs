// Comprueba que la CSP se aplica en la ventana real. Usar con el build EMBEBIDO
// (`npm run tauri build -- --debug --no-bundle`): en `tauri dev` la CSP no se aplica.
//
// 1. Lee la cabecera Content-Security-Policy que sirve Tauri.
// 2. Inyecta un <script> en línea: debe quedar BLOQUEADO (violación de script-src-elem).
//    No vale probar con eval() vía CDP: lo evaluado por DevTools está exento de la CSP.
// 3. Comprueba que Angular se renderizó (sus scripts sí deben poder ejecutarse).
// 4. Comprueba que `style-src` no lleva nonce ni hash. Si los lleva (Tauri los añade
//    cuando index.html tiene un `<style>` en línea, p. ej. por el critical CSS de
//    Angular), el navegador ignora `'unsafe-inline'` y bloquea los estilos de los
//    componentes, que Angular inyecta como `<style>` sin nonce (tarea 3.1).
//
// Uso: node scripts/check-csp.mjs <puerto>
// Sale con código 0 si la CSP está activa y la app funciona. Ver docs/TESTING.md.
import { connect, sleep } from './cdp.mjs';

const port = process.argv[2] ?? '9222';
const cdp = await connect(port);
await sleep(2000);

const result = JSON.parse(
  await cdp.evaluate(`(async () => {
    const res = await fetch(location.href);
    const violations = [];
    document.addEventListener('securitypolicyviolation', (e) => violations.push(e.violatedDirective));
    window.__inlineRan = false;
    const s = document.createElement('script');
    s.textContent = 'window.__inlineRan = true;';
    document.head.appendChild(s);
    await new Promise((r) => setTimeout(r, 200));
    return JSON.stringify({
      url: location.href,
      cspHeader: res.headers.get('content-security-policy'),
      inlineScriptExecuted: window.__inlineRan,
      violations,
      angularRendered: !!document.querySelector('sp-root h1'),
    });
  })()`),
);

const styleSrc = /style-src ([^;]*)/.exec(result.cspHeader ?? '')?.[1] ?? '';
result.styleSrcAllowsAngular =
  styleSrc.includes("'unsafe-inline'") && !/'(nonce|sha\d+)-/.test(styleSrc);

const ok =
  Boolean(result.cspHeader) &&
  result.styleSrcAllowsAngular &&
  !result.inlineScriptExecuted &&
  result.violations.includes('script-src-elem') &&
  result.angularRendered;
console.log(JSON.stringify({ ...result, ok }, null, 2));
cdp.close();
process.exit(ok ? 0 : 1);
