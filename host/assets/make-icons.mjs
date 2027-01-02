// Makes the program's .ico icons and the installer's images from the official Immich logo.
// Usage: node make-icons.mjs <rsvg-convert.exe> <work folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [renderer, work] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url));
mkdirSync(work, { recursive: true });

// The five petals, as the Immich project draws them: red, pink, yellow, blue, green.
const official = readFileSync(join(here, 'immich-logo.svg'), 'utf8');
const colors = Object.fromEntries([...official.matchAll(/\.(st\d)\{fill:(#[0-9A-F]{6});\}/gi)].map(([, name, color]) => [name, color]));
const petals = [...official.matchAll(/<path class="(st\d)" d="([^"]+)"/g)].map(([, name, path]) => ({ color: colors[name], path: path.replace(/\s+/g, ' ') }));
if (petals.length !== 5 || petals.some((petal) => !petal.color)) throw new Error('unexpected logo');

// Same framing as the icon of Immich's website.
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

/** The badge is cut out of the logo: it stays sharp on a light taskbar and on a dark one. */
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

// Taskbar and notification area at scales from 100 to 300%, then the large icons of File Explorer.
const TRAY = [16, 20, 24, 28, 32, 40, 48];
const APP = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256];
for (const [name, state] of Object.entries(states)) {
  const images = (name === 'app' ? APP : TRAY).map((size) => ({ size, png: render(`${name}-${size}`, draw(state, size), size, size) }));
  writeFileSync(join(here, `${name}.ico`), pack(images));
}

// Setup wizard: the background of its pages, with a card on the left, drawn for a window of 720 x 450 and for a scale
// of 200 %. `setup.iss` places the texts on it.
const [WIDTH, HEIGHT] = [720, 450];
const place = (x, y, size) => `translate(${x} ${y}) scale(${size / FRAME.size}) translate(${-FRAME.x} ${-FRAME.y})`;
const wizard = ({ page, top, bottom, petals }) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${WIDTH} ${HEIGHT}">
  <defs>
    <linearGradient id="card" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient>
    <clipPath id="edge"><rect x="12" y="12" width="212" height="${HEIGHT - 24}" rx="14"/></clipPath>
  </defs>
  <rect width="${WIDTH}" height="${HEIGHT}" fill="${page}"/>
  <g clip-path="url(#edge)">
    <rect width="${WIDTH}" height="${HEIGHT}" fill="url(#card)"/>
    <g transform="${place(52, 232, 300)}" opacity="${petals}">${flower(false)}</g>
  </g>
  <g transform="${place(34, 36, 60)}">${flower(false)}</g>
</svg>`;
const installer = join(here, '..', '..', 'installer', 'images');
mkdirSync(installer, { recursive: true });
for (const [name, look] of Object.entries({
  light: { page: '#ffffff', top: '#f4f6fc', bottom: '#e9edfa', petals: 0.3 },
  dark: { page: '#202020', top: '#2c2d33', bottom: '#26272e', petals: 0.28 },
})) {
  writeFileSync(join(installer, `${name}.png`), render(name, wizard(look), 2 * WIDTH, 2 * HEIGHT));
}
writeFileSync(join(installer, 'logo.png'), render('logo', draw({}, 192), 192, 192));
