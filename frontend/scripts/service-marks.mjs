// Writes public/service-marks.svg: the marks of the services in src/parties/services.json that
// Simple Icons has (https://simpleicons.org, CC0). Marks are trademarks of their owners.
//
//   npm pack simple-icons && tar xzf simple-icons-*.tgz && node scripts/service-marks.mjs package/icons
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const [folder] = process.argv.slice(2);
if (!folder) throw new Error('Which folder has the icons?');

const { services } = JSON.parse(readFileSync(here('../../src/parties/services.json'), 'utf8'));
const names = [...new Set(services.flatMap((s) => s.icon ?? []))].sort();
const symbols = names.map((name) => {
  const svg = readFileSync(join(folder, `${name}.svg`), 'utf8');
  const paths = [...svg.matchAll(/<path d="([-0-9A-Za-z., ]+)"\s*\/>/g)].map(([, d]) => `<path d="${d}"/>`);
  if (paths.length === 0) throw new Error(`Nothing drawn in ${name}`);
  return `<symbol id="${name}" viewBox="0 0 24 24">${paths.join('')}</symbol>`;
});
writeFileSync(here('../public/service-marks.svg'), `<svg xmlns="http://www.w3.org/2000/svg">\n${symbols.join('\n')}\n</svg>\n`);
