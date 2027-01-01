// A library on a real remote drive (RaiDrive, NAS): durations, space taken by the cache of the drive, originals
// intact. Nothing is written on this drive. Choose a small folder: each JPEG in it is read in full, once.
// Usage: node remote.mjs <program> <new data folder> <folder of the drive> [cache folder of the drive]
import { readdirSync, statSync } from 'node:fs';
import { basename, extname, join, resolve } from 'node:path';
import { Bench, check, finish, need, since, until } from './bench.mjs';

const MOST = 200;
const [root, data, given, cache] = process.argv.slice(2);
const folder = resolve(given);

/** Name, size, space taken and date of each file, without opening any. */
const inventory = (from) =>
  readdirSync(from, { recursive: true, withFileTypes: true }).flatMap((entry) => {
    const path = join(entry.parentPath, entry.name);
    // A cache changes while it is being walked through.
    const found = entry.isFile() && statSync(path, { throwIfNoEntry: false });
    return found ? [{ path, size: found.size, used: found.blocks * 512, modified: found.mtimeMs }] : [];
  });
/** What must not change. The space taken depends on what the drive has already downloaded. */
const state = (files) => files.map(({ path, size, modified }) => `${path}|${size}|${modified}`).sort().join('\n');
const total = (files, key = 'size') => files.reduce((sum, file) => sum + file[key], 0);
const megabytes = (bytes) => `${(bytes / 1e6).toFixed(1)} Mo`;

const before = inventory(folder);
need(`small folder, ${MOST} files at most`, before.length > 0 && before.length <= MOST, `${before.length} files, ${megabytes(total(before))}`);

const bench = await Bench.create(root, data, { limits: { cpuPercent: 50 } });
await bench.launch();
await bench.start();
await bench.admin();
await until(() => /Geodata import completed/.test(bench.log('microservices')), 120);

const types = await bench.api('GET', '/server/media-types');
const known = new Set([...types.image, ...types.video]);
const media = before.filter(({ path }) => known.has(extname(path).toLowerCase()) && !basename(path).startsWith('._'));
const { id: ownerId } = await bench.api('GET', '/users/me');
const library = await bench.api('POST', '/libraries', { ownerId, name: 'Remote test', importPaths: [folder] });
const assets = async () => (await bench.api('POST', '/search/metadata', { libraryId: library.id, size: 1000 })).assets.items;

/** Measures an operation: its duration, and what the drive kept of what it downloaded. */
const measure = async (action) => {
  const start = performance.now();
  const from = cache && total(inventory(cache), 'used');
  const result = await action();
  const kept = cache && total(inventory(cache), 'used') - from;
  return { result, text: since(start) + (cache ? `, ${megabytes(kept)} more in the cache` : '') };
};

/** Scans the library and waits for the end of the jobs: nothing left to do, three times in a row. */
const scan = async () => {
  const finished = () => bench.log('microservices').split('Finished scan of library').length;
  const scans = finished();
  await bench.api('POST', `/libraries/${library.id}/scan`);
  if (!(await until(() => finished() > scans, 900, 500))) return false;
  let quiet = 0;
  return until(async () => {
    const { active, waiting } = (await bench.status()).queues;
    quiet = active + waiting > 0 ? 0 : quiet + 1;
    return quiet === 3;
  }, 3600, 3000);
};

const first = await measure(scan);
check('first scan completed', first.result, `${media.length} files, ${megabytes(total(media))}: ${first.text}`);
const items = await assets();
check('every photo and video found', items.length === media.length, `${items.length} of ${media.length}`);
const missing = [];
for (const { id, originalFileName } of items) if (!(await bench.thumbnail(id))) missing.push(originalFileName);
check('a preview for each', missing.length === 0, missing.join(', '));

/** Reads a piece of an original, as a browser does. */
const read = async (path, from, length) => {
  const range = `bytes=${from}-${from + length - 1}`;
  const response = await fetch(`http://127.0.0.1:${bench.port}/api/assets/${path}`, { headers: { authorization: `Bearer ${bench.token}`, range } });
  return (await response.arrayBuffer()).byteLength === length;
};
const longest = media.filter(({ path }) => types.video.includes(extname(path).toLowerCase())).sort((a, b) => b.size - a.size)[0];
const film = longest && items.find(({ originalPath }) => resolve(originalPath).toLowerCase() === longest.path.toLowerCase());
if (film && longest.size > 4e6) {
  for (const [label, from] of [['at the start', 0], ['in the middle', Math.floor(longest.size / 2)]]) {
    const { result, text } = await measure(() => read(`${film.id}/video/playback`, from, 1e6));
    check(`${megabytes(longest.size)} video opened ${label}`, result, text);
  }
}

const second = await measure(scan);
check('second scan: nothing to do again', second.result && (await assets()).length === items.length, second.text);
await bench.stop();
check('originals intact, no file added', state(inventory(folder)) === state(before));
await bench.quit();
finish();
