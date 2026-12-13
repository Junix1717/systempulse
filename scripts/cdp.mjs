// Cliente mínimo del Chrome DevTools Protocol (CDP) para inspeccionar la ventana
// de Tauri (WebView2) desde fuera, sin dependencias. Lo usan los scripts de
// verificación de esta carpeta. Ver docs/TESTING.md.
//
// La app debe arrancarse con el puerto de depuración abierto:
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
//
// Ojo: el código evaluado por CDP (Runtime.evaluate) está EXENTO de la CSP de la
// página. Para probar la CSP hay que inyectar un <script> en el documento.

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Conecta con la primera página de WebView2 expuesta en `port`. */
export async function connect(port, { timeoutSeconds = 180 } = {}) {
  let page;
  for (let i = 0; i < timeoutSeconds && !page; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      page = targets.find((t) => t.type === 'page');
    } catch {
      // La app todavía no ha abierto el puerto: se reintenta.
    }
    if (!page) await sleep(1000);
  }
  if (!page) throw new Error(`No hay ninguna página de WebView2 en el puerto ${port}`);

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  const pending = new Map();
  const consoleErrors = [];
  let nextId = 0;
  // `Log.enable` reenvía las entradas que la página ya tenía (por ejemplo, la
  // violación de CSP que provoca check-csp.mjs a propósito). Solo cuentan los
  // errores posteriores a esta conexión.
  const connectedAt = Date.now();

  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    } else if (
      msg.method === 'Log.entryAdded' &&
      msg.params.entry.level === 'error' &&
      msg.params.entry.timestamp >= connectedAt
    ) {
      consoleErrors.push(msg.params.entry.text);
    }
  };
  await new Promise((resolve) => (ws.onopen = resolve));

  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = ++nextId;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });

  /** Evalúa una expresión en la página y devuelve su valor (admite promesas). */
  const evaluate = async (expression) => {
    const res = await send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (res.result.exceptionDetails) {
      throw new Error(res.result.exceptionDetails.text);
    }
    return res.result.result.value;
  };

  await send('Log.enable');
  return { send, evaluate, consoleErrors, close: () => ws.close() };
}
