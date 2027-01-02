// What starts by itself ten minutes after opening: backup of the day, then copy; search for a new version,
// announced only once. Takes about twelve minutes.
// Usage: node daily.mjs <program> <new test folder> <test-assets corpus> <signed source>
// The test program says it is older than the version of the source; all its components are links.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Bench, PROGRAM, check, finish, need, sleep, until } from './bench.mjs';

const [source, folder, corpus, feed] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
const [root, cloud, installed] = [`${folder}/programme`, `${folder}/cloud`, '4.0.0.1'];
const { version } = JSON.parse(readFileSync(`${feed}/latest.json`, 'utf8'));
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
mkdirSync(`${root}/versions/${installed}`, { recursive: true });
mkdirSync(cloud);
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
symlinkSync(realpathSync(`${source}/panel`), `${root}/panel`, 'junction');
for (const part of readdirSync(`${source}/versions/${current}`)) {
  symlinkSync(realpathSync(`${source}/versions/${current}/${part}`), `${root}/versions/${installed}/${part}`, 'junction');
}
writeFileSync(`${root}/install.json`, JSON.stringify({ current: installed }));

const time = new Date().toTimeString().slice(0, 5);
const settings = { backup: { daily: true, time }, copy: { daily: true, folder: cloud }, update: { check: true, feed }, limits: { minDiskMb: 0 } };
const fresh = await Bench.create(root, `${folder}/neuf`, settings);
// On this one, the same version was announced long ago, and there is nothing to back up.
const told = await Bench.create(root, `${folder}/prévenu`, { backup: { daily: false }, update: { check: true, feed }, ml: { enabled: false } });
writeFileSync(`${told.data}/config/recherche.json`, JSON.stringify({ checked: '2026-12-20 10:00:00', found: version }));

for (const bench of [fresh, told]) {
  await bench.launch();
  await bench.start();
  await bench.admin();
}
check('version already found, shown from the start', (await told.status()).available === version && !(await fresh.status()).available);
await fresh.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);

const start = performance.now();
const minutes = () => (performance.now() - start) / 60_000;
await sleep(8 * 60_000);
const calm = await fresh.status();
check('nothing starts during the first minutes', (await fresh.backups()).length === 0 && !calm.copy.running && !calm.copy.last && !calm.available, `${minutes().toFixed(1)} min`);

const line = (bench, text) => bench.log('app').split('\n').findIndex((line) => line.includes(text));
need('the backup of the day starts by itself', await until(async () => (await fresh.backups()).length === 1, 240, 500), `after ${minutes().toFixed(1)} min`);
const copied = await until(async () => {
  const { copy } = await fresh.status();
  return (copy.last || copy.error) && !copy.running && copy;
}, 90, 500);
const [backup] = await fresh.backups();
check('then the copy', copied && !copied.error && existsSync(`${cloud}/backups/${backup.name}`), JSON.stringify(copied));
check('in this order: the copy contains the backup of the day', line(fresh, 'copie commencée') > line(fresh, 'auvegarde'));

const available = await until(async () => (await fresh.status()).available, 90, 500);
check('new version found', available === version, `${available}, ${minutes().toFixed(1)} min`);
const announcements = (bench) => bench.log('app').split('\n').filter((line) => line.includes(`${version} est disponible`)).length;
check('announced once', announcements(fresh) === 1, `${announcements(fresh)}`);
const checked = () => JSON.parse(readFileSync(`${told.data}/config/recherche.json`, 'utf8')).checked;
check('already announced: looked for again, without saying anything more', (await until(() => !checked().startsWith('2026-12-20'), 120, 500)) && announcements(told) === 0 && (await told.status()).available === version, checked());

await sleep(60_000);
check('nothing starts again right away', (await fresh.backups()).length === 1 && fresh.log('app').split('copie commencée').length === 2 && announcements(fresh) === 1);
await Promise.all([fresh.quit(), told.quit()]);
finish();
