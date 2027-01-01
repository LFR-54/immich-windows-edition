// Copie des photos et des sauvegardes vers un autre dossier, coupée, arrêtée, reprise ; puis tout perdu, et tout retrouvé.
// Usage : node copie.mjs <programme> <dossier de données neuf> <corpus test-assets>
import { createHash } from 'node:crypto';
import { createReadStream, cpSync, existsSync, mkdirSync, readdirSync, renameSync, rmSync, statSync, truncateSync, utimesSync, writeFileSync } from 'node:fs';
import { pipeline } from 'node:stream/promises';
import { Hote, check, finish, kill, need, since, sleep, until } from './banc.mjs';

const [root, data, corpus] = process.argv.slice(2);
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const hote = await Hote.create(root, data, { limits: { minDiskMb: 0 } });
await hote.launch();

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
/** Fichiers qui manquent ou diffèrent là-bas. */
async function different(from, to, leftOut) {
  const names = files(from, leftOut);
  const same = await Promise.all(names.map(async (name) => existsSync(`${to}/${name}`) && (await digest(`${from}/${name}`)) === (await digest(`${to}/${name}`))));
  return { count: names.length, wrong: names.filter((_, index) => !same[index]) };
}
const REBUILT = ['thumbs', 'encoded-video', 'backups'];
/** Lance une copie et attend sa fin. */
async function copy() {
  const start = performance.now();
  await hote.ask({ cmd: 'copy' });
  await sleep(300);
  const state = await until(async () => {
    const { copy } = await hote.status();
    return copy.running ? undefined : copy;
  }, 90, 100);
  return { ...state, seconds: since(start) };
}

const refusal = await hote.save({ copy: { folder: `${data}/media/copie` } }).catch((error) => error.message);
check('un dossier parmi les données est refusé', /hors de celui des données/.test(refusal), refusal);
await hote.save({ copy: { folder: cloud } });

await hote.start();
await hote.admin();
const ids = [];
for (const file of ['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2']) ids.push(await hote.upload(`${corpus}/${file}`));
need('aperçus prêts', await until(async () => (await Promise.all(ids.map((id) => hote.thumbnail(id)))).every(Boolean), 240, 500));
await hote.album('Vacances');
const backup = await hote.backUp();

const first = await copy();
let seen = await different(`${data}/media`, `${cloud}/media`, REBUILT);
check('chaque photo est là-bas, à l’octet près', !first.error && seen.count > 2 && seen.wrong.length === 0, `${first.files} fichiers en ${first.seconds} ${seen.wrong.join(' ')}`);
check('ce qui se refait n’y est pas', REBUILT.every((name) => !existsSync(`${cloud}/media/${name}`)) && existsSync(`${data}/media/thumbs`));
seen = await different(`${data}/backups`, `${cloud}/backups`);
check('les sauvegardes aussi', seen.count > 1 && seen.wrong.length === 0, `${seen.count} fichiers ${seen.wrong.join(' ')}`);
const again = await copy();
check('la fois suivante, rien à recopier', again.files === 0 && !again.error && again.last >= first.last, `${again.files} fichier(s) en ${again.seconds}`);

// Un fichier assez gros pour être coupé en route. Immich, lui, ne le connaît pas.
const big = 'library/gros.mp4';
mkdirSync(`${data}/media/library`, { recursive: true });
writeFileSync(`${data}/media/${big}`, 'début');
truncateSync(`${data}/media/${big}`, 3 * 2 ** 30);
const size = () => (existsSync(`${cloud}/media/${big}`) ? statSync(`${cloud}/media/${big}`).size : 0);
await hote.ask({ cmd: 'copy' });
need('la copie du gros fichier commence', await until(() => size() > 2 ** 26, 30, 10));
const working = hote.tree().filter(({ command }) => /copy-files/.test(command));
await hote.ask({ cmd: 'copy-stop' });
let state = await until(async () => {
  const { copy } = await hote.status();
  return copy.running ? undefined : copy;
}, 10, 50);
const left = hote.tree().filter(({ command }) => /copy-files/.test(command));
check('« Arrêter » : le travail cesse, sans passer pour un échec', working.length === 1 && left.length === 0 && state && !state.error && state.last === again.last, `${working.length} processus puis ${left.length}, ${JSON.stringify(state)}`);
check('le fichier coupé ne passe pas pour entier', size() < 3 * 2 ** 30, `${(size() / 2 ** 20).toFixed(0)} Mo sur 3072`);

await hote.ask({ cmd: 'copy' });
need('elle reprend', await until(() => size() > 2 ** 26, 30, 10));
const [{ id: worker }] = hote.tree().filter(({ command }) => /copy-files/.test(command));
kill(hote.host.pid);
await hote.exited;
const gone = await until(() => {
  try {
    process.kill(worker, 0);
  } catch {
    return true;
  }
}, 5, 50);
check('hôte tué : la copie s’arrête avec lui', gone && size() < 3 * 2 ** 30, `${(size() / 2 ** 20).toFixed(0)} Mo sur 3072`);

await hote.launch();
const late = await copy();
seen = await different(`${data}/media`, `${cloud}/media`, REBUILT);
check('serveur arrêté, la copie se termine quand même', late.files === 1 && !late.error && seen.wrong.length === 0, `${late.files} fichier, ${(late.bytes / 2 ** 30).toFixed(1)} Go en ${late.seconds}`);

// Un autre dossier choisi pendant que le gros fichier, changé entre-temps, se recopie.
const second = `${data}-second`;
const beside = () => readdirSync(`${cloud}/media/library`).find((name) => /^\.iwe-[0-9a-f]{24}\.nouveau$/.test(name));
mkdirSync(second);
utimesSync(`${data}/media/${big}`, new Date(), new Date());
await hote.ask({ cmd: 'copy' });
need('le nouveau s’écrit à côté de l’ancien', await until(() => beside() && statSync(`${cloud}/media/library/${beside()}`).size > 2 ** 26, 30, 10));
await hote.save({ copy: { folder: second } });
state = await until(async () => {
  const { copy } = await hote.status();
  return copy.running ? undefined : copy;
}, 10, 50);
const still = hote.tree().filter(({ command }) => /copy-files/.test(command)).length;
check('dossier changé en pleine copie : elle cesse, l’ancien fichier reste entier', state && !state.error && !state.last && still === 0 && size() === 3 * 2 ** 30, `${still} processus, ${JSON.stringify(state)}`);
const moved = await copy();
seen = await different(`${data}/media`, `${second}/media`, REBUILT);
check('la copie suivante remplit le nouveau dossier', !moved.error && seen.wrong.length === 0 && existsSync(`${second}/backups/${backup.name}`), `${moved.files} fichiers en ${moved.seconds}`);
await hote.save({ copy: { folder: cloud } });
const back = await copy();
check('retour au premier : seul le fichier changé se recopie', back.files === 1 && !back.error && !beside(), `${back.files} fichier(s) en ${back.seconds}`);

// Le cloud n'est plus monté.
renameSync(cloud, `${cloud}-absent`);
const lost = await copy();
const { notice } = await hote.status();
check('cloud absent : l’utilisateur est prévenu', /introuvable/.test(lost.error) && !notice.good && notice.text.startsWith('Copie incomplète'), notice.text);
check('cloud absent : rien ne se crée à sa place', !existsSync(cloud));
renameSync(`${cloud}-absent`, cloud);
await hote.quit();

// L'ordinateur est perdu. Une installation neuve, et seulement ce que contient la copie.
const other = await Hote.create(root, `${data}-neuf`);
mkdirSync(`${data}-neuf/media`);
rmSync(`${cloud}/media/${big}`);
cpSync(`${cloud}/media`, `${data}-neuf/media`, { recursive: true });
cpSync(`${cloud}/backups`, `${data}-neuf/backups`, { recursive: true });
await other.launch();
await other.start();
const result = await other.outcome({ cmd: 'restore', name: backup.name });
({ accessToken: other.token } = await other.api('POST', '/auth/login', hote.account));
check('tout perdu : les albums et le compte reviennent', result.good && (await other.albums()) === 'Vacances', `${result.text} (${result.seconds})`);
const original = async (id) => {
  const answer = await fetch(`http://127.0.0.1:${other.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${other.token}` } });
  return answer.ok ? createHash('sha256').update(Buffer.from(await answer.arrayBuffer())).digest('hex') : `${answer.status}`;
};
const sources = await Promise.all(['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2'].map((file) => digest(`${corpus}/${file}`)));
const found = await Promise.all(ids.map(original));
check('tout perdu : chaque original se télécharge, intact', sources.every((hash, index) => hash === found[index]), found.map((hash) => hash.slice(0, 8)).join(', '));
await other.quit();
finish();
