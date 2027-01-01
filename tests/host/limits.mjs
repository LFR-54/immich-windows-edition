// Processor ceiling, pauses and resumption of the background work, measured during a real 4K conversion and RAW files.
// Usage: node limits.mjs <program> <new data folder> <test-assets corpus> <4K HEVC video of at least 80 s>
import { readFileSync, writeFileSync } from 'node:fs';
import { cpus } from 'node:os';
import { Bench, check, finish, need, since, sleep, until } from './bench.mjs';

const [root, data, corpus, video] = process.argv.slice(2);
const bench = await Bench.create(root, data, { limits: { cpuPercent: 10 } });
await bench.launch();
let start = performance.now();
await bench.start();
console.log(`stack ready in ${since(start)}`);
await bench.admin();
await until(() => /Geodata import completed/.test(bench.log('microservices')), 90);

/** Processor time of the whole background group, children included, according to Windows and not to the host. */
const worker = bench.tree().find((item) => item.command.includes('launch.mjs microservices')).id;
const times = () => {
  const asked = performance.now();
  const read = new Map(bench.family(worker).map((item) => [`${item.id} ${item.born}`, item.cpu]));
  // Windows sometimes takes a quarter of a second to answer: the reading dates from the middle of this wait.
  return { read, at: (asked + performance.now()) / 2 };
};
const share = async (seconds) => {
  const first = times();
  let [before, spent] = [first, 0];
  do {
    await sleep(500);
    // Process by process: one that closes takes its counter with it, and a plain sum would drop by that much.
    const after = times();
    for (const [key, cpu] of after.read) spent += cpu - (before.read.get(key) ?? 0);
    before = after;
  } while (before.at - first.at < seconds * 1000);
  return (100 * spent) / ((before.at - first.at) / 1000) / cpus().length;
};

// Copies made unique by a final byte, with no effect on the image.
const raws = ['Panasonic/DMC-GH4/4_3.rw2', 'Ricoh/GR3/Ricoh_GR3-450.DNG', 'Nikon/D80/glarus.nef', 'Canon/EOS_30D.CR2'];
const ids = [];
for (let index = 0; index < 8; index++) {
  const source = `${corpus}/formats/raw/${raws[index % raws.length]}`;
  const name = `${index}-${source.split('/').pop()}`;
  writeFileSync(`${data}/tmp/${name}`, Buffer.concat([readFileSync(source), Buffer.from([index])]));
  ids.push(await bench.upload(`${data}/tmp/${name}`));
}
ids.push(await bench.upload(video));
const converting = () => bench.tree().find((item) => item.name === 'ffmpeg.exe' && item.command.includes('encoded-video'));
await bench.save({ limits: { cpuPercent: 60 } });
check('4K conversion started by Immich', await until(converting, 90, 500));

const measure = async (percent) => {
  await bench.save({ limits: { cpuPercent: percent } });
  await sleep(1000);
  return share(8);
};
for (const percent of [10, 30, 50]) {
  const measured = await measure(percent);
  check(`${percent}% ceiling during the conversion`, measured > percent * 0.6 && measured < percent * 1.08, `${measured.toFixed(1)} % of the computer`);
}
const components = (await bench.status()).components;
console.log(components.map((item) => `${item.label} ${item.privateMb} Mo`).join(', '));

// At 50%, the video would be finished before the fourth pause.
await bench.save({ limits: { cpuPercent: 30 } });
const { machine } = await bench.status();
const hour = new Date().getHours();
const time = (value) => `${String((value + 24) % 24).padStart(2, '0')}:00`;
for (const [reason, change, back] of [
  ['user', () => bench.ask({ cmd: 'pause' }), () => bench.ask({ cmd: 'resume' })],
  ['memory', () => bench.save({ limits: { minFreeMb: machine.totalMb } }), () => bench.save({ limits: { minFreeMb: 1024 } })],
  ['disk', () => bench.save({ limits: { minDiskMb: 1e9 } }), () => bench.save({ limits: { minDiskMb: 1024 } })],
  ['schedule', () => bench.save({ limits: { window: [time(hour + 2), time(hour + 3)] } }), () => bench.save({ limits: { window: null } })],
]) {
  // A conversion that ended too early would make its absence look like a pause.
  need(`conversion under way before the "${reason}" pause`, Boolean(converting()));
  await change();
  const paused = await until(async () => (await bench.status()).paused === reason, 10);
  await sleep(1500);
  const idle = await share(3);
  await back();
  const resumed = await until(async () => (await bench.status()).paused === null, 10);
  await sleep(500);
  const again = await share(2);
  check(`"${reason}" pause during the conversion, then resumed`, paused && idle < 0.7 && resumed && again > 5, `${idle.toFixed(2)} % during, ${again.toFixed(1)} % after`);
}

await bench.save({ limits: { cpuPercent: 80 } });
start = performance.now();
const done = await until(async () => !converting() && (await Promise.all(ids.map((id) => bench.thumbnail(id)))).every(Boolean), 150, 1000);
check('previews and video made despite the pauses', done, `${ids.length} files, ${since(start)} after the last resumption`);
const refused = await bench.save({ limits: { cpuPercent: 0 } }).catch((error) => error.message);
check('dangerous setting refused', typeof refused === 'string', refused);
await bench.quit();
finish();