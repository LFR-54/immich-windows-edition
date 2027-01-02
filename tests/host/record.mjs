// Records what a real server measures during ten minutes: rest, photos, camera raws, then videos. The images of the
// documentation show these measurements (tests/panel/measures.json), and not invented ones.
// node record.mjs <program folder> <new data folder> <corpus folder> <result.json>
import { readdirSync, statSync, writeFileSync } from 'node:fs';
import { extname, join } from 'node:path';
import { Bench, check, finish, need, sleep, until } from './bench.mjs';

const [root, data, corpus, result] = process.argv.slice(2);
const files = (folder) => readdirSync(folder, { recursive: true }).map((name) => join(folder, name)).filter((path) => statSync(path).isFile());
const among = (...ends) => files(corpus).filter((path) => ends.includes(extname(path).toLowerCase())).sort((a, b) => statSync(a).size - statSync(b).size);
const photos = among('.jpg', '.jpeg', '.heic', '.hif', '.avif', '.jxl');
const raws = among('.rw2', '.arw', '.nef', '.cr2', '.dng', '.raf');
const videos = among('.mp4', '.mov');
need('photos, raws and videos in the corpus', photos.length > 20 && raws.length > 5 && videos.length > 2, [photos, raws, videos].map((list) => list.length).join(', '));

const bench = await Bench.create(root, data);
try {
  await bench.launch();
  await bench.start();
  await bench.admin();
  // Once this job has been started, nothing else happens by itself.
  await bench.idle();
  const from = Date.now();
  const at = (seconds) => sleep(Math.max(from + seconds * 1000 - Date.now(), 0));
  const send = async (list, every) => {
    for (const path of list) {
      await bench.upload(path).catch((error) => console.log(`  ${path}: ${error.message}`));
      await sleep(every);
    }
  };
  await at(100);
  await send(photos, 1500);
  await at(240);
  await send(raws, 4000);
  await at(360);
  await send(videos, 2000);
  await at(600);

  // The last reading is taken at work, if there is any left: the status and the curves then tell the same story.
  await until(async () => (await bench.status()).queues.active > 0, 20, 500);
  const [status, history] = [await bench.status(), await bench.ask({ cmd: 'history', after: 0 })];
  const last = history.at(-1).time;
  const round = (value) => Math.round(value * 10) / 10;
  const seconds = (last - history[0].time) / 1000;
  // One every two seconds, a little less often when the computer is busy.
  check('ten minutes of measurements', history.length === 300 && seconds > 580 && seconds < 660, `${history.length} over ${Math.round(seconds)} s`);
  const { machine, queues, components } = status;
  const measures = {
    machine,
    queues,
    components: components.map(({ name, running, processes, privateMb, cpuPercent }) => ({ name, running, processes, privateMb, cpuPercent: round(cpuPercent) })),
    limits: (({ cpuPercent, minFreeMb }) => ({ cpuPercent, minFreeMb }))((await bench.ask({ cmd: 'settings' })).limits),
    // Milliseconds before the last one, whole computer and Immich in percent, Immich and free memory in MiB.
    history: history.map(({ time, cpu, ownCpu, ownMb, freeMb }) => [time - last, round(cpu), round(ownCpu), ownMb, freeMb]),
  };
  const lines = measures.history.map((line) => `    ${JSON.stringify(line)}`).join(',\n');
  const text = JSON.stringify({ ...measures, history: [] }, null, 2).replace('"history": []', () => `"history": [\n${lines}\n  ]`);
  JSON.parse(text);
  writeFileSync(result, `${text}\n`);
  const own = history.map((sample) => sample.ownCpu);
  console.log(`  Immich: ${round(Math.min(...own))} to ${round(Math.max(...own))} % of the processor, ${queues.active} job(s) under way, ${queues.waiting} waiting`);
} catch (error) {
  check('recording completed', false, error.stack);
} finally {
  await bench.stop().catch(() => {});
  await bench.quit();
}
finish();
