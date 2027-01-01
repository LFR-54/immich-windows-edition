// Normal opening, icon and panel together, while an update is waiting: what the user goes through right after the
// installer. The panel opens at the moment when the host starts its first programs.
// Usage: node opening.mjs <program> <new test folder> [number of openings]
// The panel is replaced by a program without a window, which stays open: nothing appears in front of the user.
// The new version has a different "postgres.exe" each time: the antivirus then examines it as after a real
// installation, and its first start takes longer. Without this, the failure of 4.0.1.4 did not show.
import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { appendFileSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Bench, PANEL, PROGRAM, check, finish, kill, need, since, until } from './bench.mjs';

const [source, folder, count = '15'] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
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
const bench = await Bench.create(root, `${folder}/données é`);
await bench.launch();
await bench.start();
await bench.admin();
await bench.album('Precious');
await bench.quit();

const panels = () => bench.tree().filter(({ name }) => name === PANEL);
/** Closes the host like a power cut, and the panel that outlives it. */
async function cut() {
  const open = panels();
  kill(bench.host.pid);
  await bench.exited;
  for (const { id } of open) kill(id);
}

/** Makes "postgres.exe" new for the antivirus. False while Windows still holds it, right after a cut. */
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
  if (!(await until(freshen, 20, 100))) throw new Error('postgres.exe is still held after the cut');
  const before = bench.log('app').length;
  const start = performance.now();
  await bench.launch([]);
  // The check starts a first program; the backup of the database only begins after it.
  if (await until(() => bench.log('app').slice(before).includes('sauvegarde de la base'), 10, 20)) times.push(performance.now() - start);
  else stuck++;
  if (turn === 0) need('the panel stays open meanwhile', await until(() => panels().length === 1, 5));
  await cut();
}
check(`${count} openings, none blocked by the panel`, stuck === 0, `${stuck} blocked, the others off again in ${Math.round(Math.max(...times))} ms at most`);

writeFileSync(manifest, JSON.stringify({ current: versions[0], pending: versions[1] }));
const start = performance.now();
await bench.launch([]);
const done = await until(async () => install().current === versions[1] && !install().trial && (await bench.status()).phase === 'running', 60);
check('update completed, panel open', done && panels().length === 1, since(start));
check('the library is there', (await bench.albums()) === 'Precious');
check('the check can be read in the log', bench.log('app').includes('vérification de la version 4.0.1.2'));
execFileSync(`${root}/${PROGRAM}`, ['quit', '--data', bench.data], { windowsHide: true });
check('"quit" closes the panel too', (await bench.exited) === 0 && (await until(() => !running(), 10)));
finish();

/** True if a panel of this test is still alive. */
function running() {
  const script = `@(Get-Process '${PANEL.replace('.exe', '')}' -ErrorAction SilentlyContinue | Where-Object Path -eq '${resolve(root, 'panel', PANEL)}').Count`;
  return Number(execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { encoding: 'utf8', windowsHide: true })) > 0;
}
