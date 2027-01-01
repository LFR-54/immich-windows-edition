// Program and data in folders that the regional encoding of Windows cannot write (ł, 写), with spaces.
// Usage: node paths.mjs <program> <new test folder> <test-assets corpus>
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Bench, PROGRAM, check, finish, until } from './bench.mjs';

const [source, folder, corpus] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
const root = `${folder}/Hélène Łuk 写真/programme`;
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
mkdirSync(`${root}/versions/${current}`, { recursive: true });
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
writeFileSync(`${root}/install.json`, JSON.stringify({ current }));
const parts = `${source}/versions/${current}`;
for (const part of readdirSync(parts)) symlinkSync(realpathSync(`${parts}/${part}`), `${root}/versions/${current}/${part}`, 'junction');

const bench = await Bench.create(root, `${folder}/Hélène Łuk 写真/mes données`);
await bench.launch();
await bench.start();
check('full stack started', (await bench.status()).phase === 'running');
await bench.admin();

const names = {
  'photo été 写真.jpg': 'formats/jpg/el_torcal_rocks.jpg',
  'Łódź.rw2': 'formats/raw/Panasonic/DMC-GH4/4_3.rw2',
  'vidéo ñ.mp4': 'videos/eiffel-tower.mp4',
};
const ids = {};
for (const [name, file] of Object.entries(names)) ids[name] = await bench.upload(`${corpus}/${file}`, name);
for (const [name, id] of Object.entries(ids)) {
  const preview = await until(() => bench.thumbnail(id), 90, 300);
  const asset = await bench.api('GET', `/assets/${id}`);
  const camera = [asset.exifInfo?.make, asset.exifInfo?.model].filter(Boolean).join(' ') || `${asset.exifInfo?.exifImageWidth} px`;
  check(`"${name}": preview and metadata`, preview?.length > 1000 && asset.originalFileName === name && asset.exifInfo?.exifImageWidth > 0, `${camera}, preview of ${(preview?.length / 1000).toFixed(0)} KB`);
}

// External library, under a difficult name too.
const photos = `${folder}/Hélène Łuk 写真/photos de l'été`;
mkdirSync(photos);
copyFileSync(`${corpus}/formats/jpg/el_torcal_rocks.jpg`, `${photos}/plage 海.jpg`);
const { id: ownerId } = await bench.api('GET', '/users/me');
const library = await bench.api('POST', '/libraries', { ownerId, importPaths: [photos.replaceAll('\\', '/')], name: 'Été' });
await bench.api('POST', `/libraries/${library.id}/scan`);
const found = await until(async () => {
  const { assets } = await bench.api('POST', '/search/metadata', { libraryId: library.id });
  return assets.items[0];
}, 60, 500);
check('external library scanned', found?.originalFileName === 'plage 海.jpg', found?.originalPath);

const backup = await bench.backUp();
check('sauvegarde', backup.size > 1e6, `${(backup.size / 1e6).toFixed(1)} Mo en ${backup.seconds}`);
await bench.stop();
check('database stopped cleanly', /database system is shut down/.test(bench.log('postgres')));
await bench.quit();
finish();