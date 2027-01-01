// Disque presque plein : une alerte par épisode, traitements en pause, copie en attente ; puis tout reprend.
// Usage : node alertes.mjs <programme> <dossier de données neuf> <corpus test-assets>
// Aucun disque n'est rempli : le seuil est relevé au-dessus de la place libre.
import { existsSync, mkdirSync, readdirSync, statSync, statfsSync } from 'node:fs';
import { parse } from 'node:path';
import { Hote, check, finish, sleep, until } from './banc.mjs';

const [root, data, corpus] = process.argv.slice(2);
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const hote = await Hote.create(root, data, { limits: { minDiskMb: 0 }, copy: { folder: cloud } });
await hote.launch();
await hote.start();
await hote.admin();
await hote.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);

const free = (folder) => statfsSync(folder).bavail * statfsSync(folder).bsize / 2 ** 20;
const { disks } = await hote.status();
const [drive] = parse(hote.data).root;
const mine = disks.find(({ name }) => name.startsWith(drive));
check('la place libre annoncée est celle de Windows', Math.abs(mine.freeMb - free(data)) < 512, `${mine.freeMb} Mo, Windows ${free(data).toFixed(0)} Mo`);
check('chaque disque n’est compté qu’une fois', new Set(disks.map(({ name }) => name)).size === disks.length, disks.map(({ name }) => name).join(', '));

const alerts = () => hote.log('app').split('\n').filter((line) => line.includes('Le disque'));
const full = () => hote.save({ limits: { minDiskMb: 900_000_000 } });
const roomy = () => hote.save({ limits: { minDiskMb: 0 } });
await full();
const told = await until(() => alerts().length === 1, 15);
const during = await hote.status();
check('disque presque plein : l’utilisateur est prévenu', told && !during.notice.good && during.notice.text.includes('est presque plein'), during.notice?.text);
check('les traitements sont en pause', during.paused === 'disk', during.paused);
await sleep(9000);
check('une seule alerte tant que cela dure', alerts().length === 1, `${alerts().length}`);

await hote.ask({ cmd: 'copy' });
await sleep(4000);
const waiting = await hote.status();
const names = existsSync(`${cloud}/media`) ? readdirSync(`${cloud}/media`, { recursive: true }) : [];
const arrived = names.map((name) => statSync(`${cloud}/media/${name}`)).filter((item) => item.isFile()).reduce((sum, { size }) => sum + size, 0);
check('la copie attend, sans remplir davantage', waiting.copy.running && arrived === 0, `${arrived} octet(s)`);
await hote.ask({ cmd: 'copy-stop' });

await roomy();
await until(async () => !(await hote.status()).paused, 15);
await sleep(3000);
await full();
check('un nouvel épisode, une nouvelle alerte', await until(() => alerts().length === 2, 15), `${alerts().length}`);
await roomy();
await hote.quit();
finish();
