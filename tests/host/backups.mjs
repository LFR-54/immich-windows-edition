// Backup, restore, cut in the middle of a restore, damaged backup, settings alone, other folder.
// Usage: node backups.mjs <program> <new data folder> <test-assets corpus>
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, truncateSync, unlinkSync, writeFileSync } from 'node:fs';
import { Bench, check, finish, kill, need, since, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const bench = await Bench.create(root, data, { limits: { cpuPercent: 33 } });
await bench.launch();
await bench.start();
await bench.admin();

const ids = [];
for (const file of ['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2']) {
  ids.push(await bench.upload(`${corpus}/${file}`));
}
const previews = async () => (await Promise.all(ids.map((id) => bench.thumbnail(id)))).every(Boolean);
const start = performance.now();
need('previews ready before the backup', await until(previews, 240, 500), since(start));
await bench.album('Before');

const first = await bench.backUp();
check('backup while the server is running', first.reason === 'manual' && first.size > 1e6, `${(first.size / 1e6).toFixed(1)} MB in ${first.seconds}`);
check('no internal password in the backup', first.files.every(({ name }) => !name.includes('secrets')), first.files.map(({ name }) => name).join(', '));

await bench.album('After');
let result = await bench.outcome({ cmd: 'restore', name: first.name });
check("database put back as it was", result.good && (await bench.albums()) === 'Before', `${result.text} (${result.seconds})`);
check('photos and session intact', await previews());
check('safety copy taken before the restore', (await bench.backups()).some((backup) => backup.reason === 'safety'));

// Sudden cut while the database is being replaced, then immediate restart.
await bench.album('Witness');
await bench.ask({ cmd: 'restore', name: first.name });
const marker = `${data}/db/host.restoring`;
const started = await until(() => existsSync(marker), 60, 5);
await sleep(400);
const cut = started && existsSync(marker);
kill(bench.host.pid);
await bench.exited;
await bench.launch();
await bench.start();
check("restore cut halfway: original database intact", cut && (await bench.albums()) === 'Before, Witness', await bench.albums());

// A single bit changed is enough to refuse a backup.
const dump = `${data}/backups/${first.name}/base.dump`;
const bytes = readFileSync(dump);
bytes[bytes.length >> 1] ^= 1;
writeFileSync(dump, bytes);
const services = bench.services();
result = await bench.outcome({ cmd: 'restore', name: first.name });
check('damaged backup refused without stopping anything', !result.good && bench.services() === services && (await bench.albums()) === 'Before, Witness', result.text);

const second = await bench.backUp();
await bench.save({ limits: { cpuPercent: 55 }, language: 'en' });
const { settingsChanges } = await bench.status();
result = await bench.outcome({ cmd: 'restore', name: second.name, database: false, settings: true });
const settings = await bench.ask({ cmd: 'settings' });
const written = JSON.parse(readFileSync(`${data}/config/settings.json`, 'utf8'));
check('settings alone put back', result.good && settings.limits.cpuPercent === 33 && written.limits.cpuPercent === 33, `${settings.limits.cpuPercent} %`);
const restored = await bench.status();
check('the report is in the language put back', restored.language === 'fr' && /remise en place/.test(result.text), result.text);
check('the panel knows that the settings have changed', restored.settingsChanges === settingsChanges + 1, `${settingsChanges} then ${restored.settingsChanges}`);

await bench.ask({ cmd: 'delete-backup', name: second.name });
let left = await bench.backups();
check('backup erased on demand only', left.length > 0 && !left.some((backup) => backup.name === second.name), `${left.length} left`);
// Filed by date after a backup: the database put back knows the old places, the photos are in the new ones.
const unfiled = await bench.backUp();
const config = await bench.api('GET', '/system-config');
config.storageTemplate.enabled = true;
await bench.api('PUT', '/system-config', config);
await bench.api('PUT', '/jobs/storageTemplateMigration', { command: 'start', force: false }).catch(() => {});
const original = (id) => fetch(`http://127.0.0.1:${bench.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${bench.token}` } }).then(({ status }) => status);
const filed = await until(() => readdirSync(`${data}/media/library`, { recursive: true }).filter((name) => /\.(jpg|rw2)$/.test(name)).length === 2, 60);
need('photos filed by date', filed);
await bench.idle();
result = await bench.outcome({ cmd: 'restore', name: unfiled.name });
const codes = await Promise.all(ids.map(original));
check('photos filed since the backup are found again', result.good && codes.every((code) => code === 200) && /2 fichiers rangés ailleurs/.test(bench.log('app')), `codes ${codes}, ${bench.log('app').match(/.*rangés ailleurs.*/)?.[0]}`);

left = await bench.backups();
// Another backup folder: what was known of the old one says nothing about the new one.
const last = async () => (await bench.status()).backup.last;
const known = await until(last, 10, 100);
const free = 'QRSTUV'.split('').find((letter) => !existsSync(`${letter}:/`));
const refusal = await bench.save({ backup: { folder: `${free}:/Sauvegardes` } }).then(() => '', (error) => error.message);
check('a drive that is not a disk of this PC is refused', /disque de ce PC/.test(refusal) && (await last()) === known, refusal);
const other = `${data}-sauvegardes`;
mkdirSync(other);
await bench.save({ backup: { folder: other } });
check('folder changed: no backup announced', await until(async () => !(await last()), 10, 50));
const third = await bench.backUp();
check('the next one goes to the new folder', existsSync(`${other}/${third.name}/base.dump`) && Boolean(await last()), third.name);
await bench.save({ backup: { folder: null } });
check('back to the old one: its last date comes back', await until(async () => (await last()) === left[0].created, 10, 50), `${await last()}, expected ${left[0].created}`);

// Putting the settings back changes the folder too, and stops the copy started to another one.
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const fourth = await bench.backUp();
await bench.save({ copy: { folder: cloud } });
closeSync(openSync(`${data}/media/library/gros.bin`, 'w'));
truncateSync(`${data}/media/library/gros.bin`, 4 * 2 ** 30);
await bench.ask({ cmd: 'copy' });
need('a copy is under way', await until(async () => (await bench.status()).copy.running, 10, 20));
result = await bench.outcome({ cmd: 'restore', name: fourth.name, database: false, settings: true });
const { copy } = await bench.status();
check('settings put back without a copy folder: it stops', result.good && !copy.running && !copy.last && !(await bench.ask({ cmd: 'settings' })).copy.folder, JSON.stringify(copy));
unlinkSync(`${data}/media/library/gros.bin`);

await bench.quit();
finish();