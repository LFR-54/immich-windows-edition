// Ouverture normale, icône et panneau ensemble, pendant qu'une mise à jour attend : ce que vit l'utilisateur juste après
// l'installateur. Le panneau s'ouvre au moment où l'hôte lance ses premiers programmes.
// Usage : node ouverture.mjs <programme> <dossier d'essai neuf> [nombre d'ouvertures]
// Le panneau est remplacé par un programme sans fenêtre, qui reste ouvert : rien n'apparaît devant l'utilisateur.
// La nouvelle version a un « postgres.exe » différent à chaque fois : l'antivirus l'examine alors comme après une vraie
// installation, et son premier lancement dure plus longtemps. Sans cela, la panne de la 4.0.1.4 ne se voyait pas.
import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { appendFileSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Hote, PANEL, PROGRAM, check, finish, kill, need, since, until } from './banc.mjs';

const [source, folder, count = '15'] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} existe déjà`);
const root = `${folder}/programme`;
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
mkdirSync(`${root}/panel`, { recursive: true });
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
const versions = ['4.0.1-1', '4.0.1.2'];
for (const version of versions) {
  mkdirSync(`${root}/versions/${version}`, { recursive: true });
  for (const part of readdirSync(`${source}/versions/${current}`)) {
    const [from, to] = [realpathSync(`${source}/versions/${current}/${part}`), `${root}/versions/${version}/${part}`];
    if (part === 'postgres' && version === versions[1]) cpSync(from, to, { recursive: true });
    else symlinkSync(from, to, 'junction');
  }
}
const stay = 'public static class Stay { public static void Main() { System.Threading.Thread.Sleep(120000); } }';
execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
  `Add-Type -TypeDefinition '${stay}' -OutputAssembly '${resolve(root, 'panel', PANEL)}' -OutputType WindowsApplication`], { windowsHide: true });

const manifest = `${root}/install.json`;
const install = () => JSON.parse(readFileSync(manifest, 'utf8'));
writeFileSync(manifest, JSON.stringify({ current: versions[0] }));
const hote = await Hote.create(root, `${folder}/données é`);
await hote.launch();
await hote.start();
await hote.admin();
await hote.album('Précieux');
await hote.quit();

const panels = () => hote.tree().filter(({ name }) => name === PANEL);
/** Ferme l'hôte comme une coupure de courant, et le panneau qui lui survit. */
async function cut() {
  const open = panels();
  kill(hote.host.pid);
  await hote.exited;
  for (const { id } of open) kill(id);
}

/** Rend « postgres.exe » nouveau pour l'antivirus. Faux tant que Windows le tient encore, juste après une coupure. */
function freshen() {
  try {
    appendFileSync(`${root}/versions/${versions[1]}/postgres/bin/postgres.exe`, randomBytes(16));
    return true;
  } catch (error) {
    if (error.code !== 'EBUSY') throw error;
    return false;
  }
}

const times = [];
let stuck = 0;
for (let turn = 0; turn < Number(count); turn++) {
  writeFileSync(manifest, JSON.stringify({ current: versions[0], pending: versions[1] }));
  if (!(await until(freshen, 20, 100))) throw new Error('postgres.exe reste tenu après la coupure');
  const before = hote.log('app').length;
  const start = performance.now();
  await hote.launch([]);
  // La vérification lance un premier programme ; la sauvegarde de la base ne commence qu'après elle.
  if (await until(() => hote.log('app').slice(before).includes('sauvegarde de la base'), 10, 20)) times.push(performance.now() - start);
  else stuck++;
  if (turn === 0) need('le panneau reste ouvert pendant ce temps', await until(() => panels().length === 1, 5));
  await cut();
}
check(`${count} ouvertures, aucune bloquée par le panneau`, stuck === 0, `${stuck} bloquée(s), les autres reparties en ${Math.round(Math.max(...times))} ms au plus`);

writeFileSync(manifest, JSON.stringify({ current: versions[0], pending: versions[1] }));
const start = performance.now();
await hote.launch([]);
const done = await until(async () => install().current === versions[1] && !install().trial && (await hote.status()).phase === 'running', 60);
check('mise à jour menée au bout, panneau ouvert', done && panels().length === 1, since(start));
check('la photothèque est là', (await hote.albums()) === 'Précieux');
check('la vérification se lit dans le journal', hote.log('app').includes('vérification de la version 4.0.1.2'));
execFileSync(`${root}/${PROGRAM}`, ['quit', '--data', hote.data], { windowsHide: true });
check('« quit » ferme aussi le panneau', (await hote.exited) === 0 && (await until(() => !running(), 10)));
finish();

/** Vrai si un panneau de cet essai vit encore. */
function running() {
  const script = `@(Get-Process '${PANEL.replace('.exe', '')}' -ErrorAction SilentlyContinue | Where-Object Path -eq '${resolve(root, 'panel', PANEL)}').Count`;
  return Number(execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', windowsHide: true })) > 0;
}
