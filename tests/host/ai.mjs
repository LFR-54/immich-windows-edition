// AI on demand: Python starts at the first analysis, finds a photo described in French, then stops.
// Usage: node ai.mjs <program> <new data folder> <test-assets corpus> <models already downloaded>
import { symlinkSync } from 'node:fs';
import { Bench, check, finish, since, sleep, until } from './bench.mjs';

const [root, data, corpus, models] = process.argv.slice(2);
const bench = await Bench.create(root, data, { ml: { enabled: true, idleMinutes: 1 }, limits: { cpuPercent: 50 } });
symlinkSync(models, `${data}/models`, 'junction');
await bench.launch();
let start = performance.now();
await bench.start();
console.log(`stack ready in ${since(start)}`);
await bench.admin();

const python = () => bench.tree().find((item) => item.name === 'python.exe');
const ml = async () => bench.component(await bench.status(), 'ml');
check('no Python at rest', !python() && (await ml())?.running === false);

start = performance.now();
const names = ['albums/nature/prairie_falcon.jpg', 'metadata/faces/portrait.jpg', 'albums/text/craft-beer.jpg'];
const [falcon, portrait] = await Promise.all(names.map((name) => bench.upload(`${corpus}/${name}`)));
check('Python starts at the first analysis', await until(python, 60), since(start));

const search = async (query) => (await bench.api('POST', '/search/smart', { query })).assets.items.map((item) => item.id);
const found = await until(async () => (await search('un oiseau de proie').catch(() => [])).length === 3, 150, 1000);
const [first] = await search('un oiseau de proie');
check('"un oiseau de proie" (a bird of prey) finds the falcon first', found && first === falcon, since(start));
const faces = await until(async () => {
  const list = await bench.api('GET', `/faces?id=${portrait}`);
  return list.length > 0 && list.length;
}, 90, 1000);
check('face detected in the portrait', faces, `${faces} face(s)`);
const text = await until(async () => {
  const { assets } = await bench.api('POST', '/search/metadata', { ocr: 'beer' });
  return assets.items.length === 1;
}, 90, 1000);
check('photo found by the text on its label', text);
const { privateMb, running } = await ml();
check('AI memory measured by the host', running && privateMb > 100 && privateMb < 1500, `${privateMb} MB`);

start = performance.now();
const gone = await until(async () => !(await ml()).running, 100, 1000);
await sleep(500);
check('Python stops after a minute without a request', gone && !python(), since(start));
// Immich keeps the meaning of the last searches: only a new question needs Python.
start = performance.now();
const [again] = await search('un faucon posé sur une branche');
check('it comes back for a new search', again === falcon && python(), since(start));
// Memory runs short during a pause asked for by the user: the reason shown stays theirs, but the AI closes.
await bench.ask({ cmd: 'pause' });
await until(async () => (await bench.status()).paused === 'user', 10);
const still = Boolean(python());
const { totalMb } = (await bench.status()).machine;
start = performance.now();
await bench.save({ limits: { minFreeMb: totalMb } });
const freed = await until(() => !python(), 20);
check('memory short during a pause: the AI closes without waiting', still && freed && (await bench.status()).paused === 'user', since(start));
await bench.save({ limits: { minFreeMb: 1024 } });
await bench.ask({ cmd: 'resume' });
start = performance.now();
await bench.stop();
check('complete stop, no process left behind', bench.tree().length === 0, since(start));
await bench.quit();
finish();
