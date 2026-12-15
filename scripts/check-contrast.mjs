// Comprueba el contraste WCAG de los tokens de color (tarea 3.1).
//
// Lee los mixins `light-theme` y `dark-theme` de src/styles/_tokens.scss (la
// misma fuente que usa la app, sin copiar valores) y calcula el contraste de
// cada par texto/fondo con la fórmula de WCAG 2.x. El texto debe llegar a
// 4,5:1 (AA para texto normal); los bordes y la rejilla no son texto y no se
// comprueban aquí.
//
// Uso: node scripts/check-contrast.mjs   (o npm run check:contrast)
// Sale con código 1 si algún par no llega al mínimo. Ver docs/TESTING.md.
import { readFileSync } from 'node:fs';

const AA_TEXT = 4.5;
const BACKGROUNDS = ['bg', 'surface', 'surface-raised', 'surface-hover', 'surface-selected'];
const TEXTS = [
  'text',
  'muted',
  'accent',
  'cpu',
  'memory',
  'disk',
  'network',
  'warning',
  'danger',
  'unavailable',
];
// Pares especiales: [texto, fondo].
const EXTRA_PAIRS = [['on-accent', 'accent']];

const source = readFileSync(new URL('../src/styles/_tokens.scss', import.meta.url), 'utf8');

/** Las custom properties `--sp-*` con color hexadecimal de un mixin. */
function readTheme(name) {
  const block = source.match(new RegExp(`@mixin ${name} \\{([\\s\\S]*?)\\n\\}`));
  if (!block) throw new Error(`No se encontró el mixin ${name}`);
  const tokens = {};
  for (const [, key, value] of block[1].matchAll(/--sp-([\w-]+):\s*(#[0-9a-f]{6})\b/gi)) {
    tokens[key] = value.toLowerCase();
  }
  return tokens;
}

/** Luminancia relativa de un color `#rrggbb` (WCAG 2.x). */
function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const failures = [];
const report = {};
for (const theme of ['light-theme', 'dark-theme']) {
  const tokens = readTheme(theme);
  const pairs = [...TEXTS.flatMap((t) => BACKGROUNDS.map((b) => [t, b])), ...EXTRA_PAIRS];
  let worst = { ratio: Infinity };
  for (const [text, bg] of pairs) {
    if (!tokens[text] || !tokens[bg]) {
      failures.push(`${theme}: falta --sp-${tokens[text] ? bg : text}`);
      continue;
    }
    const ratio = contrast(tokens[text], tokens[bg]);
    if (ratio < worst.ratio) worst = { text, bg, ratio };
    if (ratio < AA_TEXT) failures.push(`${theme}: ${text} sobre ${bg} = ${ratio.toFixed(2)}:1`);
  }
  report[theme] = {
    pairs: pairs.length,
    worst: `${worst.text} sobre ${worst.bg} = ${worst.ratio.toFixed(2)}:1`,
  };
}

console.log(
  JSON.stringify({ minimum: AA_TEXT, report, failures, ok: failures.length === 0 }, null, 2),
);
process.exit(failures.length === 0 ? 0 : 1);
