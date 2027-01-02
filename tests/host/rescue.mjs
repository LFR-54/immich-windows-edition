// This computer is lost. Once with the remote storage still there, once without it but with the copy: the steps of the user
// guide, on a new installation each time. Plain folders stand for the clouds.
// Usage: node rescue.mjs <program> <new data folder> <test-assets corpus>
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync } from 'node:fs';
import { Bench, check, finish, kill, need, since, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const [cloud, second] = [`${data}-cloud`, `${data}-copy`].map((folder) => folder.replaceAll('/', '\\'));
mkdirSync(cloud);
mkdirSync(second);
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const photo = `${corpus}/formats/raw/Panasonic/DMC-GH4/4_3.rw2`;
const film = `${corpus}/videos/train.mov`;

const bench = await Bench.create(root, data, { limits: { cpuPercent: 50 }, store: { cacheMb: 0, settleSeconds: 2, keepMinutes: 0 } });
await bench.launch();
await bench.start();
await bench.admin();
await bench.ask({ cmd: 'store', folder: cloud });
await sleep(500);
await bench.phase('running', 120);
await bench.album('Holidays');
const [raw, video] = [await bench.upload(photo), await bench.upload(film)];
need('previews', await until(() => bench.thumbnail(raw), 240, 500));
await bench.idle();
await bench.api('PUT', `/assets/${raw}`, { description: 'Written before the loss' });
await bench.idle();
const local = () => readdirSync(`${data}/media`, { recursive: true }).filter((name) => /^(upload|encoded-video)[\\/].*\.(rw2|mov|mp4)$/.test(name));
need('everything is over there', await until(async () => (await bench.status()).store.waiting === 0 && local().length === 0, 180, 500));
// Chosen once the photos have gone.
await bench.save({ copy: { folder: second, daily: false } });
await bench.backUp();
await bench.ask({ cmd: 'copy' });
await sleep(300);
await until(async () => !(await bench.status()).copy.running, 180, 200);
need('copied', !(await bench.status()).copy.error && readdirSync(`${second}/backups`).length === 1, (await bench.status()).copy.error);
kill(bench.host.pid);
await bench.exited;

/** Follows the guide on a new computer, up to the restore. */
const rescue = async (suffix, prepare, parts) => {
  const start = performance.now();
  const other = await Bench.create(root, `${data}-pc-${suffix}`);
  await other.launch();
  await other.start();
  await prepare(other);
  await other.stop();
  for (const part of parts) cpSync(`${second}/${part}`, `${other.data}/${part}`, { recursive: true });
  await other.start();
  const [backup] = await other.backups();
  const result = await other.outcome({ cmd: 'restore', name: backup.name });
  other.token = bench.token;
  check(`${suffix}: accounts and albums are back`, result.good && (await other.albums()) === 'Holidays', `${result.text} (${since(start)})`);
  const original = async (id) => {
    const response = await fetch(`http://127.0.0.1:${other.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${other.token}` } });
    return sha(Buffer.from(await response.arrayBuffer()));
  };
  check(`${suffix}: photo and video identical`, (await original(raw)) === sha(readFileSync(photo)) && (await original(video)) === sha(readFileSync(film)));
  const { exifInfo } = await other.api('GET', `/assets/${raw}`);
  check(`${suffix}: the description too`, exifInfo.description === 'Written before the loss', exifInfo.description);
  await other.api('PUT', '/jobs/thumbnailGeneration', { command: 'start', force: true });
  const remade = () => readdirSync(`${other.data}/media/thumbs`, { recursive: true }).filter((name) => name.includes('_thumbnail.')).length === 2;
  check(`${suffix}: the thumbnails are made again`, (await until(remade, 180, 500)) && Boolean(await other.thumbnail(raw)));
  await other.idle();
  check(`${suffix}: no error left`, !(await other.status()).store.error && (await other.status()).queues.failed === 0, JSON.stringify((await other.status()).queues));
  await other.quit();
};

await rescue('storage', async (other) => {
  const { occupied } = await other.ask({ cmd: 'store', folder: cloud });
  check('storage: the library is recognised', Boolean(occupied), occupied);
  await other.ask({ cmd: 'store', folder: cloud, adopt: true });
  await sleep(500);
  await other.phase('running', 120);
}, ['backups']);
renameSync(cloud, `${cloud} lost`);
await rescue('copy', async () => {}, ['backups', 'media']);
check('nothing was written in place of the lost cloud', !existsSync(cloud));
finish();
