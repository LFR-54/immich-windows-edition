// Remote storage: a photo and a video sent, read while they leave, then from there; a folder that disappears and comes back;
// another library under the same letter; deletion; storage template; return of everything to this computer.
// A plain folder stands for the cloud: no remote drive is touched.
// Usage: node storage.mjs <program> <new data folder> <test-assets corpus>
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { Bench, check, finish, kill, need, since, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const cloud = `${data}-cloud`;
mkdirSync(cloud);
writeFileSync(`${cloud}/holidays.txt`, 'not ours');
const home = `${cloud}/Immich Windows Edition`;

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
/** Files of a library, by their path under it, without the marks of Immich. */
const files = (folder) =>
  readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && !entry.name.startsWith('.'))
    .map((entry) => `${entry.parentPath}/${entry.name}`.replaceAll('\\', '/').slice(folder.length + 1))
    .sort();
const here = () => files(`${data}/media`.replaceAll('\\', '/'));
const there = () => files(home.replaceAll('\\', '/'));
/** What must leave this computer: everything heavy, except the notes of the photos. */
const heavy = (name) => /^(upload|library|encoded-video)\/|_preview\.|_fullsize\./.test(name) && !name.endsWith('.xmp');

const bench = await Bench.create(root, data, { limits: { cpuPercent: 50 }, store: { cacheMb: 0, settleSeconds: 2, keepMinutes: 0 } });
await bench.launch();
await bench.start();
await bench.admin();

const get = async (path, range) => {
  const headers = { authorization: `Bearer ${bench.token}`, ...(range && { range: `bytes=${range[0]}-${range[1]}` }) };
  const response = await fetch(`http://127.0.0.1:${bench.port}/api${path}`, { headers, signal: AbortSignal.timeout(30_000) });
  return { status: response.status, bytes: Buffer.from(await response.arrayBuffer()) };
};
const original = async (id) => sha((await get(`/assets/${id}/original`)).bytes);
const store = async () => (await bench.status()).store;
/** Everything has been sent, and the cache is empty. */
const settled = (seconds = 120) => until(async () => {
  const { waiting, away } = await store();
  return !away && waiting === 0 && !here().some(heavy);
}, seconds, 300);

// Sent before the choice of a remote storage: it must follow.
const photo = `${corpus}/formats/raw/Panasonic/DMC-GH4/4_3.rw2`;
const early = await bench.upload(photo);
const spare = await bench.upload(`${corpus}/formats/webp/denali.webp`);
need('preview of the raw photo', await until(() => bench.thumbnail(early), 240, 500));

const refusal = await bench.save({ store: { folder: cloud } }).then(() => '', (error) => error.message);
check('the folder is not an ordinary setting', /store/.test(refusal), refusal);
const inside = await bench.ask({ cmd: 'store', folder: `${data}/media` }).then(() => '', (error) => error.message);
check('a folder of the data is refused', inside !== '', inside);
let answer = await bench.ask({ cmd: 'store', folder: cloud.replaceAll('/', '\\') });
check('next to other files, the library gets a folder of its own', answer.folder?.endsWith('Immich Windows Edition') && existsSync(home), answer.folder);
await sleep(500);
await bench.phase('running', 120);
let start = performance.now();
check('what was already here follows', await settled(), since(start));
check('the photo is there, identical', there().some((name) => name.endsWith('.rw2') && sha(readFileSync(`${home}/${name}`)) === sha(readFileSync(photo))), there().join(', '));
check('Immich gives it from there', (await original(early)) === sha(readFileSync(photo)) && Boolean(await bench.thumbnail(early)));
check('small thumbnails stay on this computer', here().some((name) => name.includes('_thumbnail.')) && !there().some((name) => name.includes('_thumbnail.')));

// A video watched while it is being converted and sent, then from there.
const film = `${corpus}/videos/train.mov`;
const expected = readFileSync(film);
const video = await bench.upload(film);
let reads = 0;
let wrong = 0;
const places = new Set();
start = performance.now();
const middle = [expected.length >> 1, (expected.length >> 1) + 99_999];
const gone = await until(async () => {
  const { status, bytes } = await get(`/assets/${video}/original`, undefined).catch(() => ({ status: 0, bytes: Buffer.alloc(0) }));
  reads++;
  if (status !== 200 || bytes.length !== expected.length || sha(bytes) !== sha(expected)) wrong++;
  places.add(here().some((name) => name.endsWith('.mov')) ? 'here' : 'there');
  return places.has('there') && (await store()).waiting === 0 && there().some((name) => name.startsWith('encoded-video/'));
}, 240, 150);
check('the video reads the same before, during and after its departure', gone && wrong === 0 && places.has('here'), `${reads} reads, ${wrong} wrong, ${since(start)}`);
await bench.idle();
need('the converted video has left too', await settled());
const played = await get(`/assets/${video}/video/playback`, [0, 999_999]);
const converted = there().find((name) => name.startsWith('encoded-video/'));
check('the converted video plays from there', played.status === 206 && played.bytes.equals(readFileSync(`${home}/${converted}`).subarray(0, 1_000_000)), converted);
const piece = await get(`/assets/${video}/original`, middle);
check('a piece in the middle of the original', piece.bytes.equals(expected.subarray(middle[0], middle[1] + 1)), `code ${piece.status}`);

// A description is written in the notes of the photo: they stay here, a copy goes there.
await bench.api('PUT', `/assets/${early}`, { description: 'Written later' });
check('notes of a photo: kept here, copied there', await until(() => [here(), there()].every((list) => list.some((name) => name.endsWith('.xmp'))), 60, 300), here().filter((name) => name.endsWith('.xmp')).join(', '));

// The cloud disappears: everything goes on, and nothing is written in its place.
const twins = there().filter((name) => name.startsWith('upload/') && /\.(rw2|webp)$/.test(name));
need('two photos are only there', twins.length === 2 && !here().some((name) => twins.includes(name)));
const unplugged = `${cloud} unplugged`;
await until(() => {
  try {
    renameSync(cloud, unplugged);
    return true;
  } catch {
    return false;
  }
}, 20, 200);
const late = await bench.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);
need('preview of a photo sent without the cloud', await until(() => bench.thumbnail(late), 120, 500));
check('the absence is shown', await until(async () => (await store()).away, 60, 300), (await store()).error);
const absent = await get(`/assets/${early}/original`);
check('a photo that is there is said to be unavailable, not absent, and Immich goes on', absent.status === 503 && (await get('/server/ping')).status === 200, `code ${absent.status}`);
check('nothing is created in its place', !existsSync(cloud) && here().some((name) => name.endsWith('.jpg') && name.startsWith('upload/')));
// Another library under the same letter, with files of the same name.
for (const name of twins) {
  mkdirSync(dirname(`${home}/${name}`), { recursive: true });
  writeFileSync(`${home}/${name}`, 'of another library');
}
writeFileSync(`${home}/.immich-windows-edition-store.json`, '{"id":"another"}');
const foreign = await get(`/assets/${early}/original`);
await bench.api('DELETE', '/assets', { ids: [spare], force: true });
await sleep(5000);
check('another library is neither read nor changed', foreign.status === 503 && there().join() === twins.join() && twins.every((name) => readFileSync(`${home}/${name}`, 'utf8') === 'of another library'), `code ${foreign.status}`);
rmSync(cloud, { recursive: true });
renameSync(unplugged, cloud);
start = performance.now();
check('back: the photo leaves in its turn', await settled(120), since(start));
check('and the first one can be read again', (await original(early)) === sha(readFileSync(photo)));
check('the photo deleted meanwhile goes too', await until(() => !there().some((name) => name.endsWith('.webp') && name.startsWith('upload/')), 120, 500), since(start));

// A cut of the host while a file is being sent.
const big = await bench.upload(`${corpus}/videos/waterfall.mp4`);
await until(() => there().some((name) => name.endsWith('.mp4') && name.startsWith('upload/')), 30, 5);
kill(bench.host.pid);
await bench.exited;
await bench.launch();
await bench.start();
check('cut while sending: it goes to the end', await settled(240) && (await original(big)) === sha(readFileSync(`${corpus}/videos/waterfall.mp4`)));

// Backups follow the library without any other setting.
await bench.backUp();
await bench.ask({ cmd: 'copy' });
await sleep(300);
await until(async () => !(await bench.status()).copy.running, 60, 200);
const { copy } = await bench.status();
check('the backups go there too, and the photos are not copied twice', existsSync(`${home}/backups`) && readdirSync(`${home}/backups`).length > 0 && !existsSync(`${home}/media`) && !copy.error, JSON.stringify(copy));

// A copy chosen afterwards: the originals that already left this computer are fetched from there.
const second = `${data}-copy`;
mkdirSync(second);
const copyOn = () => bench.save({ copy: { folder: second.replaceAll('/', '\\'), daily: false } });
const copyOff = () => bench.save({ copy: { folder: null } });
/** An ordinary copy, which trusts what it remembers. */
const copied = async () => {
  await bench.ask({ cmd: 'copy', complete: false });
  await sleep(300);
  await until(async () => !(await bench.status()).copy.running, 120, 200);
  return (await bench.status()).copy;
};
const originals = () => there().filter((name) => /^(upload|library)\//.test(name) && !name.endsWith('.xmp'));
/** Every original is in the copy, and none is on this computer. */
const inCopy = () => !here().some((name) => originals().includes(name)) && originals().every((name) => existsSync(`${second}/media/${name}`) && sha(readFileSync(`${second}/media/${name}`)) === sha(readFileSync(`${home}/${name}`)));
await copyOn();
let taken = await copied();
check('a copy chosen later also takes what had left', !taken.error && originals().length >= 4 && inCopy(), `${originals().length} originals, ${JSON.stringify(taken)}`);
check('with the backups', readdirSync(`${second}/backups`).length > 0);
taken = await copied();
check('once is enough', !taken.error && taken.files === 0, `${taken.files} files`);
rmSync(`${second}/media`, { recursive: true });
taken = await copied();
check('the photos of the copy were erased: they come back', !taken.error && taken.files >= originals().length && inCopy(), `${taken.files} files`);
await copyOff();
await bench.upload(`${corpus}/formats/png/density_plot.png`);
need('a photo leaves while no copy is chosen', await settled());
await copyOn();
taken = await copied();
check('the same folder chosen again: it is taken too, and only it', !taken.error && taken.files === 1 && inCopy(), `${taken.files} files`);
await copyOff();

// Deleted for good in Immich: gone from there too.
const before = there().length;
await bench.api('DELETE', '/assets', { ids: [big], force: true });
check('a deletion reaches the remote storage', await until(() => there().length < before && !there().some((name) => name.startsWith('upload/') && name.endsWith('.mp4')), 60, 300), `${before} then ${there().length} files`);

// Filed by date: the files move there, without coming back.
const config = await bench.api('GET', '/system-config');
config.storageTemplate.enabled = true;
await bench.api('PUT', '/system-config', config);
await bench.api('PUT', '/jobs/storageTemplateMigration', { command: 'start', force: false }).catch((error) => console.log(`       ${error.message}`));
const filed = await until(() => there().some((name) => name.startsWith('library/') && name.endsWith('.rw2')) && !there().some((name) => name.startsWith('upload/') && name.endsWith('.rw2')), 90, 500);
check('filed by date over there, with nothing left behind', filed && !there().some((name) => name.startsWith('upload/')), there().filter((name) => !name.startsWith('backups/')).join(', '));
check('still readable', (await original(early)) === sha(readFileSync(photo)) && (await original(late)).length === 64);
await bench.idle();
await settled();

// A photo erased in the cloud must not pass for one erased in Immich.
const raw = `${home}/${there().find((name) => name.endsWith('.rw2'))}`;
renameSync(raw, `${cloud}/trash.rw2`);
await copyOn();
taken = await copied();
check('a photo missing over there is missing in the copy: this is said, and the others are taken', taken.error?.includes('.rw2') && inCopy(), taken.error);
renameSync(`${cloud}/trash.rw2`, raw);
taken = await copied();
check('found again, it is copied', !taken.error && taken.files === 1 && inCopy(), `${taken.files} files`);
await copyOff();
renameSync(raw, `${cloud}/trash.rw2`);
let end = await bench.outcome({ cmd: 'store-off' });
check('a missing photo stops the return, and only it is missing', !end.good && (await store()).lost === 1 && end.text.includes('.rw2') && Boolean((await store()).folder) && !(await store()).returning, end.text);
renameSync(`${cloud}/trash.rw2`, raw);

// Everything comes back, and the cloud is no longer needed.
const wanted = there().filter((name) => heavy(name));
start = performance.now();
await bench.ask({ cmd: 'store-off' });
const returned = await until(async () => !(await store()).folder, 180, 300);
await bench.phase('running', 120);
check('everything is back on this computer', returned && wanted.every((name) => here().includes(name)), `${wanted.length} files in ${since(start)}`);
check('identical to what stays there', wanted.every((name) => sha(readFileSync(`${data}/media/${name}`)) === sha(readFileSync(`${home}/${name}`))));
renameSync(cloud, unplugged);
check('Immich no longer needs the cloud', (await original(early)) === sha(readFileSync(photo)) && (await original(video)) === sha(expected));
renameSync(unplugged, cloud);

// Chosen again: this library is known there, but the user must say so.
answer = await bench.ask({ cmd: 'store', folder: home });
check('a library already there is not taken without a word', Boolean(answer.occupied), answer.occupied);
answer = await bench.ask({ cmd: 'store', folder: home, adopt: true });
await sleep(500);
await bench.phase('running', 120);
start = performance.now();
check('taken over, nothing is sent twice', Boolean(answer.folder) && (await settled()), since(start));
check('still readable from there', (await original(early)) === sha(readFileSync(photo)));

// The same photo is lost for good: the return ends without it if the user says so.
renameSync(raw, `${cloud}/trash.rw2`);
end = await bench.outcome({ cmd: 'store-off', partial: true });
await until(async () => !(await store()).folder, 30, 200);
await bench.phase('running', 120);
check('the return ends without it on demand', !end.good && !(await store()).folder && (await original(video)) === sha(expected), end.text);
renameSync(`${cloud}/trash.rw2`, raw);
await bench.ask({ cmd: 'store', folder: home, adopt: true });
await sleep(500);
await bench.phase('running', 120);
check('found again and taken over', (await settled()) && (await original(early)) === sha(readFileSync(photo)));

// Starting again from scratch: nothing is erased there.
bench.token = undefined;
const count = wanted.length;
const result = await bench.outcome({ cmd: 'reset', keepPhotos: false });
const aside = readdirSync(home).find((name) => name.startsWith('photos-'));
check('reset: the files there are only set aside', result.good && aside && files(`${home}/${aside}`.replaceAll('\\', '/')).filter(heavy).length >= count, `${result.text} (${result.seconds})`);
check('the file of someone else has never moved', readFileSync(`${cloud}/holidays.txt`, 'utf8') === 'not ours');
check('no error left', !(await store()).error, (await store()).error ?? '');
await bench.quit();
finish();
