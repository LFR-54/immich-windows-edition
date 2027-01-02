// Reset: accounts, albums and conversions erased, photos kept aside or not, backup that brings them back, cut halfway.
// Usage: node reset.mjs <program> <new data folder> <test-assets corpus>
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import { Bench, check, finish, kill, need, since, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const bench = await Bench.create(root, data, { limits: { cpuPercent: 33 } });
const outside = `${data}-library`;
mkdirSync(outside);
copyFileSync(`${corpus}/albums/nature/prairie_falcon.jpg`, `${outside}/falcon.jpg`);
await bench.launch();
await bench.start();

const digest = (file) => createHash('sha256').update(readFileSync(file)).digest('hex');
const files = (folder) => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile()).map((entry) => `${entry.parentPath}/${entry.name}`);
const photo = `${corpus}/formats/jpg/el_torcal_rocks.jpg`;
const aside = () => readdirSync(data).filter((name) => name.startsWith('photos-')).map((name) => `${data}/${name}`);

/** A library with an album, a photo sent and an external one. */
async function fill(album) {
  await bench.admin();
  const id = await bench.upload(photo);
  need('preview ready', await until(() => bench.thumbnail(id), 240, 500));
  await bench.album(album);
}
const empty = async () => {
  const { isInitialized } = await bench.api('GET', '/server/config');
  return !isInitialized && (await until(async () => (await bench.status()).setupNeeded, 20));
};
const reset = (options = {}) => bench.outcome({ cmd: 'reset', ...options });

await fill('First');
const { id: ownerId } = await bench.api('GET', '/users/me');
const library = await bench.api('POST', '/libraries', { ownerId, name: 'Outside', importPaths: [outside] });
await bench.api('POST', `/libraries/${library.id}/scan`);
need('external photo found', await until(async () => (await bench.api('POST', '/search/metadata', { libraryId: library.id })).assets.items.length === 1, 60));

const first = reset();
const seen = await bench.steps('running');
const { text, good, seconds } = await first;
check('reset while the server is running', good && (await empty()), `${text} (${seconds})`);
check('its steps are shown, then those of the start', seen.some(({ text }) => text === 'backup=running reset=waiting') && seen.some(({ text }) => text === 'backup=done reset=running') && seen.at(-1).text.startsWith('checks=done'), seen.map(({ text }) => text).join(' > '));
const [kept] = aside();
check('the photo sent is kept aside, identical', kept && files(kept).some((file) => file.endsWith('.jpg') && digest(file) === digest(photo)), kept);
check('no thumbnail left', files(`${data}/media/thumbs`).every((file) => file.endsWith('.immich')));
check('the external library is untouched', digest(`${outside}/falcon.jpg`) === digest(`${corpus}/albums/nature/prairie_falcon.jpg`));
const [backup] = await bench.backups();
check('a backup was made first', backup?.reason === 'safety', backup?.name);
check('the settings stay', (await bench.ask({ cmd: 'settings' })).limits.cpuPercent === 33);

// The backup brings the accounts and the albums back.
const old = bench.account;
const result = await bench.outcome({ cmd: 'restore', name: backup.name });
({ accessToken: bench.token } = await bench.api('POST', '/auth/login', old));
check('the backup brings the albums back', result.good && (await bench.albums()) === 'First', result.text);

// Everything, this time, and the power goes out halfway.
bench.token = undefined;
await bench.ask({ cmd: 'reset', keepPhotos: false, settings: true });
need('the order is written before anything is erased', await until(() => existsSync(`${data}/config/reset.json`), 60, 1));
kill(bench.host.pid);
await bench.exited;
const start = performance.now();
await bench.launch();
await bench.ask({ cmd: 'start' });
await bench.phase('running', 120);
check('cut halfway: the next start goes to the end', (await empty()) && !existsSync(`${data}/config/reset.json`), since(start));
check('no other photo kept aside', aside().length === 1 && files(`${data}/media/upload`).every((file) => file.endsWith('.immich')));
const settings = await bench.ask({ cmd: 'settings' });
check('settings reset, except the ports and the language', settings.limits.cpuPercent !== 33 && settings.web.port === bench.port && settings.language === 'fr', `${settings.limits.cpuPercent} %, port ${settings.web.port}`);
await bench.save({ update: { check: false } });

await bench.start();
await fill('Second');
check('the new library works', (await bench.albums()) === 'Second');
await bench.stop();
// Stopped, it can be reset too.
bench.token = undefined;
const last = await reset({ keepPhotos: false });
check('reset while the server is stopped', last.good && (await empty()), `${last.text} (${last.seconds})`);
await bench.quit();
finish();
