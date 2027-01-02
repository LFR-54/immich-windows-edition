// Local exercise of the check called before the Inno files are copied. No installation.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import {
  closeSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, renameSync, rmSync, rmdirSync, symlinkSync, unlinkSync, writeFileSync,
} from 'node:fs';
import { join } from 'node:path';
import { checkGuide, guideFiles } from './guide.mjs';

const [work, launcher] = process.argv.slice(2);
const root = mkdtempSync(join(work, 'paths-'));
const app = join(root, 'Programme');
const data = join(root, 'Données');
const reply = join(root, 'etat.txt');
const copying = join(app, 'setup', 'copying.txt');
const version = readFileSync(new URL('release.txt', import.meta.url), 'utf8').trim();
function run(mode = 'check', folder = app, library = data, language = undefined) {
  const cmd = [join(import.meta.dirname, 'setup.mjs'), mode, folder, library, version, reply, ...(language ? [language] : [])];
  const result = spawnSync(process.execPath, cmd, { windowsHide: true, timeout: 30000 });
  if (result.error) throw result.error;
  return result.status;
}
/** Answers of the last action, as the wizard reads them. */
const answers = () => readFileSync(reply, 'utf8').replace(/^\uFEFF/, '').trimEnd().split('\r\n');
const json = path => JSON.parse(readFileSync(path, 'utf8'));

assert.equal(guideFiles.size, 20);
checkGuide([...guideFiles]);
assert.throws(() => checkGuide([...guideFiles].slice(0, -1)), /Incomplete/);
assert.throws(() => checkGuide([...guideFiles, 'draft.md']), /outside the guide/);
mkdirSync(app);
assert.equal(run(), 0);
for (const name of ['guide', 'panel']) {
  const path = join(app, name);
  mkdirSync(path);
  const marker = join(path, 'keep.txt');
  writeFileSync(marker, 'present', { flag: 'wx' });
  assert.equal(run(), 13);
  assert.equal(readFileSync(marker, 'utf8'), 'present');
  // A file with our name proves nothing. The mark of our copy does: interrupted, it is taken up again.
  copyFileSync(launcher, join(app, 'ImmichWindowsEdition.new'));
  assert.equal(run(), 13);
  unlinkSync(join(app, 'ImmichWindowsEdition.new'));
  mkdirSync(join(app, 'setup'));
  writeFileSync(copying, 'something else');
  assert.equal(run(), 13);
  copyFileSync(new URL('copying.txt', import.meta.url), copying);
  assert.equal(run(), 0);
  unlinkSync(copying);
  rmdirSync(join(app, 'setup'));
  unlinkSync(marker);
  rmdirSync(path);
}
copyFileSync(launcher, join(app, 'ImmichWindowsEdition.new'));
mkdirSync(join(app, 'setup'));
copyFileSync(new URL('copying.txt', import.meta.url), copying);
assert.equal(run('commit'), 0);
rmdirSync(join(app, 'setup'));
assert.deepEqual(readdirSync(app).sort(), ['ImmichWindowsEdition.exe', 'install.json']);
// Wherever the previous update stands, a more recent one takes its place; an older one is refused without changing anything.
const manifest = join(app, 'install.json');
const installed = readFileSync(manifest);
// 4.0.1-5 and 4.0.1.6 came before 4.0.1.1.
const [older, between, newer] = ['4.0.1-5', '4.0.1.6', version.replace(/\d+$/, (number) => Number(number) + 1)];
for (const [before, after] of [
  [{ current: older }, { current: older, pending: version }],
  [{ current: older, pending: between }, { current: older, pending: version }],
  [{ current: older, pending: version }, { current: older, pending: version }],
  [{ current: between, previous: older, trial: true }, { current: between, previous: older, trial: true, pending: version }],
  [{ current: version, previous: older, trial: true }, { current: version, previous: older, trial: true, pending: version }],
  [{ current: older, previous: version, trial: true }, { current: older, previous: version, trial: true }],
  [{ current: version, previous: older }, { current: version, previous: older }],
  [{ current: older, pending: newer }],
  [{ current: newer, previous: older, trial: true }],
]) {
  writeFileSync(manifest, JSON.stringify({ ...before, data }));
  copyFileSync(launcher, join(app, 'ImmichWindowsEdition.new'));
  for (const mode of ['inspect', 'check', 'commit']) assert.equal(run(mode), after ? 0 : 10, mode + ' ' + JSON.stringify(before));
  assert.deepEqual(JSON.parse(readFileSync(manifest, 'utf8')), { ...(after ?? before), data });
  if (!after) unlinkSync(join(app, 'ImmichWindowsEdition.new'));
}
// An antivirus holds the manifest at the moment of replacing it: the publication waits, then comes through.
writeFileSync(manifest, JSON.stringify({ current: older, data }));
copyFileSync(launcher, join(app, 'ImmichWindowsEdition.new'));
const hold = "$file = [IO.File]::Open($env:HELD, 'Open', 'Read', 'Read'); 'held'; Start-Sleep -Milliseconds 1500";
const reader = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', hold],
  { env: { ...process.env, HELD: manifest }, stdio: ['ignore', 'pipe', 'inherit'], windowsHide: true });
const closed = once(reader, 'exit');
assert.match(String((await once(reader.stdout, 'data'))[0]), /held/);
assert.equal(run('commit'), 0);
assert.equal(JSON.parse(readFileSync(manifest, 'utf8')).pending, version);
await closed;
writeFileSync(manifest, installed);
const marker = join(data, 'keep.txt');
writeFileSync(marker, 'present', { flag: 'wx' });
assert.equal(run(), 0);
const dirs = ['guide', 'panel', 'setup', 'licences', 'versions', join('versions', version), join('versions', version, 'server')];
for (const name of dirs) {
  const path = join(app, name);
  for (const target of [data, join(root, 'absent')]) {
    symlinkSync(target, path, 'junction');
    try {
      assert.equal(run(), 13, name);
    } finally {
      unlinkSync(path);
    }
  }
  mkdirSync(path);
}
assert.equal(run(), 0);
assert.deepEqual(readdirSync(data).sort(), ['.immich-windows-edition.json', 'keep.txt']);
assert.equal(readFileSync(marker, 'utf8'), 'present');
for (const name of dirs.reverse()) rmdirSync(join(app, name));
// Program installed in another folder: the library follows it once the old one is gone, and not before.
const other = join(root, 'Programme déplacé');
const owner = () => JSON.parse(readFileSync(join(data, '.immich-windows-edition.json'), 'utf8')).app;
function commit() {
  copyFileSync(launcher, join(other, 'ImmichWindowsEdition.new'));
  assert.equal(run('commit', other), 0);
}
mkdirSync(other);
commit();
assert.equal(owner(), app);
unlinkSync(join(app, 'install.json'));
// Drive of the old program unplugged: its absence proves nothing.
const mark = join(data, '.immich-windows-edition.json');
const letter = [...'QRSTUV'].find((each) => !existsSync(each + ':\\'));
writeFileSync(mark, JSON.stringify({ app: letter + ':\\Programme', data }));
commit();
assert.equal(owner(), letter + ':\\Programme');
writeFileSync(mark, JSON.stringify({ app, data }));
commit();
assert.equal(owner(), other);
// Without a database, it is not a library: nothing is erased. With it, everything is, even without a settings file.
assert.equal(run('remove', other), 13);
assert.equal(readFileSync(marker, 'utf8'), 'present');
mkdirSync(join(data, 'db'));
writeFileSync(join(data, 'db', 'PG_VERSION'), '19');
assert.equal(run('remove', app), 11);
assert.equal(run('remove', other), 0);
assert(!existsSync(data));
for (const path of [join(app, 'ImmichWindowsEdition.exe'), join(other, 'install.json'), join(other, 'ImmichWindowsEdition.exe')]) unlinkSync(path);
for (const path of [app, other]) rmdirSync(path);

// Folders of the time when the program was called "Vitrine": they take its name, together or after a cut.
const product = 'Immich Windows Edition';
const [programs, libraries] = ['Programmes', 'Données'].map((name) => join(root, name));
const [was, is] = ['Vitrine', product].map((name) => ({ app: join(programs, name), data: join(libraries, name) }));
function former() {
  for (const path of [programs, libraries]) rmSync(path, { recursive: true, force: true });
  for (const path of [was.app, join(was.data, 'db'), join(was.data, 'config')]) mkdirSync(path, { recursive: true });
  writeFileSync(join(was.data, 'db', 'PG_VERSION'), '19');
  writeFileSync(join(was.data, 'config', 'vitrine.json'), '{"web":{"port":2283}}');
  writeFileSync(join(was.data, '.vitrine-install.json'), JSON.stringify(was));
  writeFileSync(join(was.app, 'install.json'), JSON.stringify({ current: between, previous: older, data: was.data }));
}
function adopted() {
  assert.equal(run('adopt', existsSync(was.app) ? was.app : is.app, was.data), 0);
  assert.deepEqual(answers(), [is.data, '0', is.app]);
  assert.deepEqual(readdirSync(programs), [product]);
  assert.deepEqual(readdirSync(libraries), [product]);
  assert.deepEqual(json(join(is.app, 'install.json')), { current: between, previous: older, data: is.data });
  assert.equal(json(join(is.data, '.immich-windows-edition.json')).data, is.data);
  assert(!existsSync(join(is.data, '.vitrine-install.json')));
  copyFileSync(launcher, join(is.app, 'ImmichWindowsEdition.new'));
  assert.equal(run('commit', is.app, was.data, 'en'), 0);
  assert.deepEqual(json(join(is.app, 'install.json')), { current: between, previous: older, data: is.data, pending: version });
  assert.deepEqual(json(join(is.data, '.immich-windows-edition.json')), is);
  // The host renames the settings later: the language goes where they are.
  assert.deepEqual(json(join(is.data, 'config', 'vitrine.json')), { web: { port: 2283 }, language: 'en' });
  assert.equal(run('size', is.app, is.data), 0);
}
former();
assert.equal(run('inspect', was.app, was.data), 0);
assert.deepEqual(answers(), [was.data, '0', is.app, is.data, between]);
adopted();
// Cut after the library was renamed, and before it was written down.
former();
renameSync(was.data, is.data);
assert.equal(run('inspect', was.app, was.data), 0);
assert.deepEqual(answers(), [is.data, '0', is.app, is.data, between]);
adopted();
// An empty folder in the way goes; one in use keeps the old name where it is.
former();
mkdirSync(is.app);
adopted();
former();
mkdirSync(is.data);
writeFileSync(join(is.data, 'mine.txt'), 'present');
assert.equal(run('adopt', was.app, was.data), 0);
assert.deepEqual(answers(), [was.data, '0', is.app]);
assert.equal(readFileSync(join(is.data, 'mine.txt'), 'utf8'), 'present');
assert.equal(json(join(is.app, 'install.json')).data, was.data);
// A library kept by an uninstall, taken by a new installation.
former();
rmSync(programs, { recursive: true });
mkdirSync(is.app, { recursive: true });
assert.equal(run('adopt', is.app, was.data), 0);
assert.deepEqual(answers(), [is.data, '0', is.app]);
assert.deepEqual(json(join(is.data, '.immich-windows-edition.json')), { app: was.app, data: is.data });
copyFileSync(launcher, join(is.app, 'ImmichWindowsEdition.new'));
assert.equal(run('commit', is.app, is.data), 0);
assert.deepEqual(json(join(is.data, '.immich-windows-edition.json')), is);
// A file open in the folder prevents the rename: nothing is lost, and the next attempt succeeds.
former();
writeFileSync(join(was.app, 'open.txt'), 'open');
writeFileSync(join(was.data, 'open.txt'), 'open');
for (const path of [join(was.app, 'install.json'), join(was.app, 'open.txt'), join(was.data, 'open.txt')]) {
  const held = openSync(path, 'r');
  assert.equal(run('adopt', was.app, was.data), 14, path);
  closeSync(held);
  assert.equal(json(join(was.app, 'install.json')).data, was.data);
  assert(existsSync(join(was.data, 'db', 'PG_VERSION')) && !existsSync(is.app) && !existsSync(is.data));
  assert(!readdirSync(was.app).some(file => file.endsWith('.tmp')));
}
unlinkSync(join(was.app, 'open.txt'));
adopted();
for (const path of [programs, libraries]) rmSync(path, { recursive: true });
unlinkSync(reply);
rmdirSync(root);
console.log('Guide and paths checked, 14 junctions refused, data kept, then erased on demand, old folders renamed.');
