// Local exercise of the check called before the Inno files are copied. No installation.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmdirSync, symlinkSync, unlinkSync, writeFileSync,
} from 'node:fs';
import { join } from 'node:path';
import { checkGuide, guideFiles } from './guide.mjs';

const [work, launcher] = process.argv.slice(2);
const root = mkdtempSync(join(work, 'paths-'));
const app = join(root, 'Programme');
const data = join(root, 'Données');
const reply = join(root, 'etat.txt');
const copying = join(app, 'setup', 'copie.txt');
const version = readFileSync(new URL('release.txt', import.meta.url), 'utf8').trim();
function run(mode = 'check', folder = app) {
  const cmd = [join(import.meta.dirname, 'setup.mjs'), mode, folder, data, version, reply];
  const result = spawnSync(process.execPath, cmd, { windowsHide: true, timeout: 30000 });
  if (result.error) throw result.error;
  return result.status;
}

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
  copyFileSync(new URL('copie.txt', import.meta.url), copying);
  assert.equal(run(), 0);
  unlinkSync(copying);
  rmdirSync(join(app, 'setup'));
  unlinkSync(marker);
  rmdirSync(path);
}
copyFileSync(launcher, join(app, 'ImmichWindowsEdition.new'));
mkdirSync(join(app, 'setup'));
copyFileSync(new URL('copie.txt', import.meta.url), copying);
assert.equal(run('commit'), 0);
rmdirSync(join(app, 'setup'));
assert.deepEqual(readdirSync(app).sort(), ['ImmichWindowsEdition.exe', 'install.json']);
// Wherever the previous update stands, a more recent one takes its place; an older one is refused without changing anything.
const manifest = join(app, 'install.json');
const installed = readFileSync(manifest);
const [older, between, newer] = ['4.0.1-4', '4.0.1-5', version.replace(/\d+$/, (number) => Number(number) + 1)];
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
assert.deepEqual(readdirSync(data).sort(), ['.vitrine-install.json', 'keep.txt']);
assert.equal(readFileSync(marker, 'utf8'), 'present');
for (const name of dirs.reverse()) rmdirSync(join(app, name));
// Program installed in another folder: the library follows it once the old one is gone, and not before.
const other = join(root, 'Programme déplacé');
const owner = () => JSON.parse(readFileSync(join(data, '.vitrine-install.json'), 'utf8')).app;
function commit() {
  copyFileSync(launcher, join(other, 'ImmichWindowsEdition.new'));
  assert.equal(run('commit', other), 0);
}
mkdirSync(other);
commit();
assert.equal(owner(), app);
unlinkSync(join(app, 'install.json'));
// Drive of the old program unplugged: its absence proves nothing.
const mark = join(data, '.vitrine-install.json');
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
for (const path of [join(app, 'ImmichWindowsEdition.exe'), join(other, 'install.json'), join(other, 'ImmichWindowsEdition.exe'), reply]) unlinkSync(path);
for (const path of [app, other, root]) rmdirSync(path);
console.log('Guide and paths checked, 14 junctions refused, data kept, then erased on demand.');
