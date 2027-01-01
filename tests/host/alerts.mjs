// Drive almost full: one alert per episode, background work paused, copy waiting; then everything resumes.
// Usage: node alerts.mjs <program> <new data folder> <test-assets corpus>
// No drive is filled: the threshold is raised above the free space.
import { existsSync, mkdirSync, readdirSync, statSync, statfsSync } from 'node:fs';
import { parse } from 'node:path';
import { Bench, check, finish, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const bench = await Bench.create(root, data, { limits: { minDiskMb: 0 }, copy: { folder: cloud } });
await bench.launch();
await bench.start();
await bench.admin();
await bench.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);

const free = (folder) => statfsSync(folder).bavail * statfsSync(folder).bsize / 2 ** 20;
const { disks } = await bench.status();
const [drive] = parse(bench.data).root;
const mine = disks.find(({ name }) => name.startsWith(drive));
check('the free space announced is that of Windows', Math.abs(mine.freeMb - free(data)) < 512, `${mine.freeMb} MB, Windows ${free(data).toFixed(0)} MB`);
check('each drive is counted only once', new Set(disks.map(({ name }) => name)).size === disks.length, disks.map(({ name }) => name).join(', '));

const alerts = () => bench.log('app').split('\n').filter((line) => line.includes('Le disque'));
const full = () => bench.save({ limits: { minDiskMb: 900_000_000 } });
const roomy = () => bench.save({ limits: { minDiskMb: 0 } });
await full();
const told = await until(() => alerts().length === 1, 15);
const during = await bench.status();
check('drive almost full: the user is told', told && !during.notice.good && during.notice.text.includes('est presque plein'), during.notice?.text);
check('background work is paused', during.paused === 'disk', during.paused);
await sleep(9000);
check('a single alert as long as it lasts', alerts().length === 1, `${alerts().length}`);

await bench.ask({ cmd: 'copy' });
await sleep(4000);
const waiting = await bench.status();
const names = existsSync(`${cloud}/media`) ? readdirSync(`${cloud}/media`, { recursive: true }) : [];
const arrived = names.map((name) => statSync(`${cloud}/media/${name}`)).filter((item) => item.isFile()).reduce((sum, { size }) => sum + size, 0);
check('the copy waits, without filling it any further', waiting.copy.running && arrived === 0, `${arrived} byte(s)`);
await bench.ask({ cmd: 'copy-stop' });

await roomy();
await until(async () => !(await bench.status()).paused, 15);
await sleep(3000);
await full();
check('a new episode, a new alert', await until(() => alerts().length === 2, 15), `${alerts().length}`);
await roomy();
await bench.quit();
finish();
