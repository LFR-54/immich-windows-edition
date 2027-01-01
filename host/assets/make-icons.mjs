// Tire du logo officiel d'Immich les icônes .ico du programme et les images de l'installateur.
// Usage : node make-icons.mjs <rsvg-convert.exe> <dossier de travail>
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [renderer, work] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url));
mkdirSync(work, { recursive: true });

// Les cinq pétales, tels que les dessine le projet Immich : rouge, rose, jaune, bleu, vert.
const official = readFileSync(join(here, 'immich-logo.svg'), 'utf8');
const colors = Object.fromEntries([...official.matchAll(/\.(st\d)\{fill:(#[0-9A-F]{6});\}/gi)].map(([, name, color]) => [name, color]));
const petals = [...official.matchAll(/<path class="(st\d)" d="([^"]+)"/g)].map(([, name, path]) => ({ color: colors[name], path: path.replace(/\s+/g, ' ') }));
if (petals.length !== 5 || petals.some((petal) => !petal.color)) throw new Error('logo inattendu');

// Même cadrage que l'icône du site d'Immich.
const FRAME = { x: 100, y: 88, size: 591 };
const GREYS = ['#7b828e', '#a7adb8', '#bcc1ca', '#6e7582', '#8f96a2'];
const states = {
  app: {},
  running: {},
  stopped: { grey: true },
  paused: { badge: '#f59e0b' },
  failed: { grey: true, badge: '#dc2626' },
};

const flower = (grey) => petals.map(({ color, path }, index) => `<path fill="${grey ? GREYS[index] : color}" d="${path}"/>`).join('');

/** La pastille se découpe dans le logo : elle reste nette sur une barre claire comme sur une barre sombre. */
const draw = ({ grey, badge }, size) => {
  const small = size <= 32;
  const radius = small ? 27 : 23;
  const center = 100 - radius;
  const sign = badge === '#f59e0b'
    ? `<path fill="#fff" d="M${center - 10} ${center - 11}h7v22h-7zM${center + 3} ${center - 11}h7v22h-7z"/>`
    : `<path fill="#fff" d="M${center - 4} ${center - 14}h8v17h-8zM${center - 4} ${center + 7}h8v8h-8z"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 100 100">
  <mask id="cut"><rect width="100" height="100" fill="#fff"/>${badge ? `<circle cx="${center}" cy="${center}" r="${radius + 5}" fill="#000"/>` : ''}</mask>
  <g mask="url(#cut)"><g transform="scale(${100 / FRAME.size}) translate(${-FRAME.x} ${-FRAME.y})">${flower(grey)}</g></g>
  ${badge ? `<circle cx="${center}" cy="${center}" r="${radius}" fill="${badge}"/>${sign}` : ''}
</svg>`;
};

const render = (name, svg, width, height) => {
  const [source, png] = [join(work, `${name}.svg`), join(work, `${name}.png`)];
  writeFileSync(source, svg);
  execFileSync(renderer, ['-w', String(width), '-h', String(height), '-o', png, source]);
  return readFileSync(png);
};

const pack = (images) => {
  const header = Buffer.alloc(6 + 16 * images.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  images.forEach(({ size, png }, index) => {
    const entry = 6 + 16 * index;
    header.writeUInt8(size % 256, entry);
    header.writeUInt8(size % 256, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(png.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += png.length;
  });
  return Buffer.concat([header, ...images.map(({ png }) => png)]);
};

// Barre des tâches et zone de notification aux échelles de 100 à 300 %, puis grandes icônes de l'Explorateur.
const TRAY = [16, 20, 24, 28, 32, 40, 48];
const APP = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256];
for (const [name, state] of Object.entries(states)) {
  const images = (name === 'app' ? APP : TRAY).map((size) => ({ size, png: render(`${name}-${size}`, draw(state, size), size, size) }));
  writeFileSync(join(here, `${name}.ico`), pack(images));
}

// Assistant d'installation : grande image de la dernière page, petite image des autres, fonds transparents.
const wizard = (width, height, scale, top) => {
  const left = (width - scale * FRAME.size) / 2;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <g transform="translate(${left} ${top}) scale(${scale}) translate(${-FRAME.x} ${-FRAME.y})">${flower(false)}</g>
</svg>`;
};
const installer = join(here, '..', '..', 'installer', 'images');
mkdirSync(installer, { recursive: true });
writeFileSync(join(installer, 'grande.png'), render('grande', wizard(656, 1256, 0.72, 415), 656, 1256));
writeFileSync(join(installer, 'petite.png'), render('petite', wizard(232, 232, 0.29, 30), 232, 232));
