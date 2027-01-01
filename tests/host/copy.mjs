// Copy of the photos and backups to another folder, cut, stopped, resumed; then everything lost, and everything recovered.
// Usage: node copy.mjs <program> <new data folder> <test-assets corpus>
import { createHash } from 'node:crypto';
import { createReadStream, cpSync, existsSync, mkdirSync, readdirSync, renameSync, rmSync, statSync, truncateSync, utimesSync, writeFileSync } from 'node:fs';
import { pipeline } from 'node:stream/promises';
import { Bench, check, finish, kill, need, since, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const bench = await Bench.create(root, data, { limits: { minDiskMb: 0 } });
await bench.launch();

const digest = async (path) => {
  const hash = createHash('sha256');
  await pipeline(createReadStream(path), hash);
  return hash.digest('hex');
};
const files = (folder, leftOut = []) =>
  readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => `${entry.parentPath}/${entry.name}`.slice(folder.length + 1).replaceAll('\\', '/'))
    .filter((name) => !leftOut.some((folder) => name.startsWith(`${folder}/`)))
    .sort();
/** Files that are missing or different in the copy. */
async function different(from, to, leftOut) {
  const names = files(from, leftOut);
  const same = await Promise.all(names.map(async (name) => existsSync(`${to}/${name}`) && (await digest(`${from}/${name}`)) === (await digest(`${to}/${name}`))));
  return { count: names.length, wrong: names.filter((_, index) => !same[index]) };
}
const REBUILT = ['thumbs', 'encoded-video', 'backups'];
/** Starts a copy and waits for its end. */
async function copy() {
  const start = performance.now();
  await bench.ask({ cmd: 'copy' });
  await sleep(300);
  const state = await until(async () => {
    const { copy } = await bench.status();
    return copy.running ? undefined : copy;
  }, 90, 100);
  return { ...state, seconds: since(start) };
}

const refusal = await bench.save({ copy: { folder: `${data}/media/copie` } }).catch((error) => error.message);
check('a folder inside the data is refused', /hors de celui des données/.test(refusal), refusal);
await bench.save({ copy: { folder: cloud } });

await bench.start();
await bench.admin();
const ids = [];
for (const file of ['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2']) ids.push(await bench.upload(`${corpus}/${file}`));
need('previews ready', await until(async () => (await Promise.all(ids.map((id) => bench.thumbnail(id)))).every(Boolean), 240, 500));
await bench.album('Holidays');
const backup = await bench.backUp();

const first = await copy();
let seen = await different(`${data}/media`, `${cloud}/media`, REBUILT);
check('every photo is in the copy, byte for byte', !first.error && seen.count > 2 && seen.wrong.length === 0, `${first.files} files in ${first.seconds} ${seen.wrong.join(' ')}`);
check('what can be made again is not in it', REBUILT.every((name) => !existsSync(`${cloud}/media/${name}`)) && existsSync(`${data}/media/thumbs`));
seen = await different(`${data}/backups`, `${cloud}/backups`);
check('the backups too', seen.count > 1 && seen.wrong.length === 0, `${seen.count} files ${seen.wrong.join(' ')}`);
const again = await copy();
check('the next time, nothing to copy again', again.files === 0 && !again.error && again.last >= first.last, `${again.files} file(s) in ${again.seconds}`);

// A file large enough to be cut on the way. Immich does not know it.
const big = 'library/gros.mp4';
mkdirSync(`${data}/media/library`, { recursive: true });
writeFileSync(`${data}/media/${big}`, 'start');
truncateSync(`${data}/media/${big}`, 3 * 2 ** 30);
const size = () => (existsSync(`${cloud}/media/${big}`) ? statSync(`${cloud}/media/${big}`).size : 0);
await bench.ask({ cmd: 'copy' });
need('the copy of the large file starts', await until(() => size() > 2 ** 26, 30, 10));
const working = bench.tree().filter(({ command }) => /copy-files/.test(command));
await bench.ask({ cmd: 'copy-stop' });
let state = await until(async () => {
  const { copy } = await bench.status();
  return copy.running ? undefined : copy;
}, 10, 50);
const left = bench.tree().filter(({ command }) => /copy-files/.test(command));
check('"Stop": the work ends, without passing for a failure', working.length === 1 && left.length === 0 && state && !state.error && state.last === again.last, `${working.length} processes then ${left.length}, ${JSON.stringify(state)}`);
check('the interrupted file does not pass for a whole one', size() < 3 * 2 ** 30, `${(size() / 2 ** 20).toFixed(0)} MB of 3072`);

await bench.ask({ cmd: 'copy' });
need('it resumes', await until(() => size() > 2 ** 26, 30, 10));
const [{ id: worker }] = bench.tree().filter(({ command }) => /copy-files/.test(command));
kill(bench.host.pid);
await bench.exited;
const gone = await until(() => {
  try {
    process.kill(worker, 0);
  } catch {
    return true;
  }
}, 5, 50);
check('host killed: the copy stops with it', gone && size() < 3 * 2 ** 30, `${(size() / 2 ** 20).toFixed(0)} MB of 3072`);

await bench.launch();
const late = await copy();
seen = await different(`${data}/media`, `${cloud}/media`, REBUILT);
check('server stopped, the copy finishes all the same', late.files === 1 && !late.error && seen.wrong.length === 0, `${late.files} file, ${(late.bytes / 2 ** 30).toFixed(1)} GB in ${late.seconds}`);

// Another folder chosen while the large file, changed in the meantime, is being copied again.
const second = `${data}-second`;
const beside = () => readdirSync(`${cloud}/media/library`).find((name) => /^\.iwe-[0-9a-f]{24}\.nouveau$/.test(name));
mkdirSync(second);
utimesSync(`${data}/media/${big}`, new Date(), new Date());
await bench.ask({ cmd: 'copy' });
need('the new one is written next to the old one', await until(() => beside() && statSync(`${cloud}/media/library/${beside()}`).size > 2 ** 26, 30, 10));
await bench.save({ copy: { folder: second } });
state = await until(async () => {
  const { copy } = await bench.status();
  return copy.running ? undefined : copy;
}, 10, 50);
const still = bench.tree().filter(({ command }) => /copy-files/.test(command)).length;
check('folder changed during a copy: it ends, the old file stays whole', state && !state.error && !state.last && still === 0 && size() === 3 * 2 ** 30, `${still} processes, ${JSON.stringify(state)}`);
const moved = await copy();
seen = await different(`${data}/media`, `${second}/media`, REBUILT);
check('the next copy fills the new folder', !moved.error && seen.wrong.length === 0 && existsSync(`${second}/backups/${backup.name}`), `${moved.files} files in ${moved.seconds}`);
await bench.save({ copy: { folder: cloud } });
const back = await copy();
check('back to the first one: only the changed file is copied again', back.files === 1 && !back.error && !beside(), `${back.files} file(s) in ${back.seconds}`);

// The cloud is no longer mounted.
renameSync(cloud, `${cloud}-absent`);
const lost = await copy();
const { notice } = await bench.status();
check('cloud absent: the user is told', /introuvable/.test(lost.error) && !notice.good && notice.text.startsWith('Copie incomplète'), notice.text);
check('cloud absent: nothing is created in its place', !existsSync(cloud));
renameSync(`${cloud}-absent`, cloud);
await bench.quit();

// The computer is lost. A new installation, and only what the copy contains.
const other = await Bench.create(root, `${data}-neuf`);
mkdirSync(`${data}-neuf/media`);
rmSync(`${cloud}/media/${big}`);
cpSync(`${cloud}/media`, `${data}-neuf/media`, { recursive: true });
cpSync(`${cloud}/backups`, `${data}-neuf/backups`, { recursive: true });
await other.launch();
await other.start();
const result = await other.outcome({ cmd: 'restore', name: backup.name });
({ accessToken: other.token } = await other.api('POST', '/auth/login', bench.account));
check('everything lost: the albums and the account come back', result.good && (await other.albums()) === 'Holidays', `${result.text} (${result.seconds})`);
const original = async (id) => {
  const answer = await fetch(`http://127.0.0.1:${other.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${other.token}` } });
  return answer.ok ? createHash('sha256').update(Buffer.from(await answer.arrayBuffer())).digest('hex') : `${answer.status}`;
};
const sources = await Promise.all(['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2'].map((file) => digest(`${corpus}/${file}`)));
const found = await Promise.all(ids.map(original));
check('everything lost: each original downloads, intact', sources.every((hash, index) => hash === found[index]), found.map((hash) => hash.slice(0, 8)).join(', '));
await other.quit();
finish();
