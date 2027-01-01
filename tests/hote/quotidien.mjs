// Ce qui part tout seul dix minutes après l'ouverture : sauvegarde du jour, puis copie ; recherche d'une nouvelle version,
// annoncée une seule fois. Dure une douzaine de minutes.
// Usage : node quotidien.mjs <programme> <dossier d'essai neuf> <corpus test-assets> <source signée>
// Le programme d'essai se dit plus ancien que la version de la source ; tous ses composants sont des liens.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Hote, PROGRAM, check, finish, need, sleep, until } from './banc.mjs';

const [source, folder, corpus, feed] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} existe déjà`);
const [root, cloud, installed] = [`${folder}/programme`, `${folder}/cloud`, '4.0.1-0'];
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
const fresh = await Hote.create(root, `${folder}/neuf`, settings);
// Chez celui-ci, la même version a été annoncée il y a longtemps, et rien n'est à sauvegarder.
const told = await Hote.create(root, `${folder}/prévenu`, { backup: { daily: false }, update: { check: true, feed }, ml: { enabled: false } });
writeFileSync(`${told.data}/config/recherche.json`, JSON.stringify({ checked: '2026-12-20 10:00:00', found: version }));

for (const hote of [fresh, told]) {
  await hote.launch();
  await hote.start();
  await hote.admin();
}
check('version déjà trouvée, affichée dès l’ouverture', (await told.status()).available === version && !(await fresh.status()).available);
await fresh.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);

const start = performance.now();
const minutes = () => (performance.now() - start) / 60_000;
await sleep(8 * 60_000);
const calm = await fresh.status();
check('rien ne part pendant les premières minutes', (await fresh.backups()).length === 0 && !calm.copy.running && !calm.copy.last && !calm.available, `${minutes().toFixed(1)} min`);

const line = (hote, text) => hote.log('app').split('\n').findIndex((line) => line.includes(text));
need('la sauvegarde du jour part seule', await until(async () => (await fresh.backups()).length === 1, 240, 500), `après ${minutes().toFixed(1)} min`);
const copied = await until(async () => {
  const { copy } = await fresh.status();
  return (copy.last || copy.error) && !copy.running && copy;
}, 90, 500);
const [backup] = await fresh.backups();
check('puis la copie', copied && !copied.error && existsSync(`${cloud}/backups/${backup.name}`), JSON.stringify(copied));
check('dans cet ordre : la copie contient la sauvegarde du jour', line(fresh, 'copie commencée') > line(fresh, 'auvegarde'));

const available = await until(async () => (await fresh.status()).available, 90, 500);
check('nouvelle version trouvée', available === version, `${available}, ${minutes().toFixed(1)} min`);
const announcements = (hote) => hote.log('app').split('\n').filter((line) => line.includes(`${version} est disponible`)).length;
check('annoncée une fois', announcements(fresh) === 1, `${announcements(fresh)}`);
const checked = () => JSON.parse(readFileSync(`${told.data}/config/recherche.json`, 'utf8')).checked;
check('déjà annoncée : recherchée de nouveau, sans rien redire', (await until(() => !checked().startsWith('2026-12-20'), 120, 500)) && announcements(told) === 0 && (await told.status()).available === version, checked());

await sleep(60_000);
check('rien ne recommence aussitôt', (await fresh.backups()).length === 1 && fresh.log('app').split('copie commencée').length === 2 && announcements(fresh) === 1);
await Promise.all([fresh.quit(), told.quit()]);
finish();
