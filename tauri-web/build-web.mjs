// Arma la carpeta dist/ que va dentro de la app (Android y Windows).
// Es la misma web, pero con Firebase, los íconos y la letra guardados dentro,
// para que la app abra aunque no haya internet.
import { cpSync, mkdirSync, readFileSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dist = join(root, 'dist');
const nm = join(root, 'node_modules');
const need = (p) => { if (!existsSync(p)) throw new Error('Falta ' + p + ' (corre npm ci primero)'); return p; };

rmSync(dist, { recursive: true, force: true });
mkdirSync(join(dist, 'vendor'), { recursive: true });

for (const f of ['app.js', 'firebase-config.js', 'manifest.json']) cpSync(join(root, f), join(dist, f));
cpSync(join(root, 'icons'), join(dist, 'icons'), { recursive: true });

// Firebase
for (const f of ['firebase-app-compat.js', 'firebase-auth-compat.js', 'firebase-database-compat.js'])
  cpSync(need(join(nm, 'firebase', f)), join(dist, 'vendor', f));

// Íconos Tabler
const tabler = need(join(nm, '@tabler', 'icons-webfont', 'dist'));
mkdirSync(join(dist, 'vendor', 'tabler', 'fonts'), { recursive: true });
cpSync(join(tabler, 'tabler-icons.min.css'), join(dist, 'vendor', 'tabler', 'tabler-icons.min.css'));
for (const f of ['tabler-icons.woff2', 'tabler-icons.woff', 'tabler-icons.ttf'])
  cpSync(join(tabler, 'fonts', f), join(dist, 'vendor', 'tabler', 'fonts', f));

// Letra Plus Jakarta Sans (solo caracteres latinos: incluye á, é, ñ, ¿, ¡)
const jak = need(join(nm, '@fontsource', 'plus-jakarta-sans'));
mkdirSync(join(dist, 'vendor', 'jakarta', 'files'), { recursive: true });
let css = '';
for (const w of [400, 500, 600, 700, 800]) {
  css += readFileSync(join(jak, `latin-${w}.css`), 'utf8') + '\n';
  for (const ext of ['woff2', 'woff']) {
    const f = `plus-jakarta-sans-latin-${w}-normal.${ext}`;
    cpSync(join(jak, 'files', f), join(dist, 'vendor', 'jakarta', 'files', f));
  }
}
writeFileSync(join(dist, 'vendor', 'jakarta', 'jakarta.css'), css);

// index.html con rutas locales
let html = readFileSync(join(root, 'index.html'), 'utf8');
const swaps = [
  [/<link rel="preconnect"[^>]*>\s*/g, ''],
  [/https:\/\/cdn\.jsdelivr\.net\/npm\/@tabler\/icons-webfont@[\d.]+\/dist\/tabler-icons\.min\.css/, 'vendor/tabler/tabler-icons.min.css'],
  [/https:\/\/fonts\.googleapis\.com\/css2\?family=Plus\+Jakarta\+Sans[^"]*/, 'vendor/jakarta/jakarta.css'],
  [/https:\/\/cdn\.jsdelivr\.net\/npm\/firebase@[\d.]+\/(firebase-[a-z]+-compat\.js)/g, 'vendor/$1'],
];
for (const [re, to] of swaps) {
  const before = html;
  html = html.replace(re, to);
  if (html === before) throw new Error('No se encontró en index.html: ' + re);
}
if (/cdn\.jsdelivr|googleapis\.com\/css/.test(html)) throw new Error('Quedó una ruta externa en index.html');
writeFileSync(join(dist, 'index.html'), html);
console.log('dist/ listo');
