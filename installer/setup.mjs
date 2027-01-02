// Executed only by the per-user installer with its own Node runtime.
// No network or optional package. Do not follow junctions during inspection or removal.
import { closeSync, existsSync, fsyncSync, lstatSync, mkdirSync, openSync, readFileSync, readdirSync, renameSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, parse, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';

const [op, rootArg, requested, version, response, language] = process.argv.slice(2);
const root = resolve(rootArg);
const manifest = join(root, 'install.json');
const read = path => JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
const stop = code => process.exit(code);
const program = 'ImmichWindowsEdition';
const product = 'Immich Windows Edition';
const MARKER = '.immich-windows-edition.json';
/** Names used up to 4.0.1.6, when the program was called "Vitrine". */
const former = { folder: 'vitrine', marker: '.vitrine-install.json', settings: 'vitrine.json' };
// The first five releases were written 4.0.1-5: one of them may be the version installed.
const shape = /^\d+\.\d+\.\d+[.-]\d+$/;
function ordinary(path, directory, optional = false) {
  // existsSync follows the link and can miss a junction whose target is unavailable.
  const stat = lstatSync(path, { throwIfNoEntry: !optional });
  if (!stat && optional) return;
  if (stat.isSymbolicLink() || (directory ? !stat.isDirectory() : !stat.isFile())) stop(13);
  return stat;
}
function parents(path) {
  const parent = dirname(path);
  if (parent !== path) parents(parent);
  ordinary(path, true, true);
}
/** True if something else has the file or the folder open. */
const held = error => ['EACCES', 'EBUSY', 'EPERM'].includes(error.code);
/** An antivirus reading the target for an instant must not fail the installation once its files are copied. */
function publish(from, to) {
  for (let left = 100; ; left--) {
    try { return renameSync(from, to); }
    catch (error) {
      if (!left || !held(error)) throw error;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
    }
  }
}
function atomic(path, content) {
  const tmp = path + '.' + randomUUID() + '.tmp';
  const file = openSync(tmp, 'wx');
  try {
    writeFileSync(file, JSON.stringify(content, null, 2) + '\n');
    fsyncSync(file);
  } finally { closeSync(file); }
  try { publish(tmp, path); }
  catch (error) { unlinkSync(tmp); throw error; }
}
function visit(path, remove = false) {
  ordinary(path, true);
  let size = 0;
  for (const name of readdirSync(path)) {
    const child = join(path, name);
    const stat = lstatSync(child);
    if (stat.isSymbolicLink()) stop(13);
    if (stat.isDirectory()) size += visit(child, remove);
    else if (stat.isFile()) {
      size += stat.size;
      if (remove) unlinkSync(child);
    } else stop(13);
  }
  if (remove) rmdirSync(path);
  return size;
}
/** One answer per line, for setup.iss. */
function report(...answers) {
  writeFileSync(response, '\uFEFF' + answers.join('\r\n') + '\r\n', 'utf8');
}
/** Installation that opted this data folder into deletion, in lower case. */
function owner(marker) {
  try {
    const { app, data } = read(marker);
    return { app: app.toLowerCase(), data: data.toLowerCase() };
  } catch { return {}; }
}
/** True only when the disk answers and holds no installation there: an unplugged one proves nothing. */
function gone(app) {
  if (!existsSync(parse(app).root)) return false;
  try {
    lstatSync(join(app, 'install.json'));
    return false;
  } catch (error) { return error.code === 'ENOENT'; }
}
/** Numbers that put a version in order: 4.0.1-5 and 4.0.1.6 came before 4.0.1.1, where the count started again. */
function rank(text) {
  if (!shape.test(text)) stop(11);
  const numbers = text.split(/[.-]/).map(Number);
  if (text.includes('-') || text === '4.0.1.6') numbers.splice(3, 0, 0);
  return numbers;
}
function compare(a, b) {
  const x = rank(a), y = rank(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
}
function inside(a, b) {
  return a === b || a.startsWith(b + '\\');
}
/** Place of a folder of ours under the present name. If something is already there, the folder keeps its old name. */
function renamed(path) {
  if (basename(path).toLowerCase() !== former.folder) return path;
  const target = join(dirname(path), product);
  const stat = lstatSync(target, { throwIfNoEntry: false });
  return !stat || (stat.isDirectory() && !readdirSync(target).length) ? target : path;
}
function rename(from, to) {
  if (existsSync(to)) rmdirSync(to);
  publish(from, to);
}
/** Library of the manifest. Cut between two steps of "adopt", it may already have its present name. */
function library(path) {
  const moved = join(dirname(path), product);
  const cut = basename(path).toLowerCase() === former.folder && !existsSync(path) && existsSync(join(moved, 'db', 'PG_VERSION'));
  return cut ? moved : path;
}
try {
  parents(root);
  const existing = !!ordinary(manifest, false, true);
  const install = existing ? read(manifest) : {};
  if (existing && (!shape.test(install.current) || typeof install.data !== 'string')) stop(11);
  const data = existing ? library(install.data) : requested;
  if (!/^[a-z]:[\\/][^:*?"<>|\r\n]+$/i.test(data) || /(^|[\\/])(\.\.?|[^\\/]*[ .])([\\/]|$)/.test(data)) stop(13);
  const dir = resolve(data);
  const a = root.toLowerCase(), b = dir.toLowerCase();
  if (inside(a,b) || inside(b,a) || dirname(root) === root || dirname(dir) === dir) stop(13);
  parents(dir);
  const marker = join(dir, MARKER);
  const copying = join(root, 'setup', 'copying.txt');
  if (op === 'inspect' || op === 'check' || op === 'commit') {
    if (!shape.test(version)) stop(11);
    // An update that is pending or on trial gives way to a more recent one. If the trial had started, the host first
    // puts back the version and the database from before, then takes this one.
    if (existing && compare(version, install.pending ?? install.current) < 0) stop(10);
    if (op !== 'commit') {
      // Never delete an existing folder that does not come from the installation.
      // The wizard erases the old DLLs of the panel after quit, before placing the new ones.
      for (const file of [program + '.exe', program + '.new']) ordinary(join(root, file), false, true);
      ordinary(join(root, 'versions'), true, true);
      // Written by the copy, so after this check, and removed by "commit": these folders are then ours.
      ordinary(join(root, 'setup'), true, true);
      const interrupted = !!ordinary(copying, false, true) && readFileSync(copying, 'utf8').startsWith(product);
      for (const name of ['panel', 'guide', 'setup', 'licences', join('versions', version)]) {
        const path = join(root, name);
        if (!ordinary(path, true, true)) continue;
        if (!existing && !interrupted && (name === 'panel' || name === 'guide')) stop(13);
        visit(path);
      }
      report(dir, 0, renamed(root), renamed(dir), install.current ?? '');
    } else {
      mkdirSync(dir, { recursive: true });
      // Only a previously empty directory, or one containing just the supplied
      // test configuration, can be opted into deletion at uninstall time.
      // A library kept by an uninstall follows the application to its new folder.
      const content = readdirSync(dir);
      const { app, data: owned } = ordinary(marker, false, true) ? owner(marker) : {};
      const moved = owned === b && app !== a && gone(app);
      if (moved || !content.length || (content.length === 1 && content[0] === 'config' &&
          ordinary(join(dir,'config'),true) && readdirSync(join(dir,'config')).every(name => name === 'settings.json'))) {
        atomic(marker, { app: root, data: dir });
      }
      if (language) speak(join(dir, 'config'));
      const staged = join(root, program + '.new');
      ordinary(staged,false);
      publish(staged,join(root, program + '.exe'));
      // An interrupted trial first goes back to the version from before: that is the one we start from.
      const pending = (install.trial ? install.previous : install.current) === version ? undefined : version;
      if (!existing) atomic(manifest, { current: version, data: dir });
      else if (install.pending !== pending) atomic(manifest, { ...install, pending });
      if (ordinary(copying, false, true)) unlinkSync(copying);
    }
  } else if (op === 'adopt') {
    // The program is closed. Each step leaves an installation that still opens, and can be taken up again.
    const [app, home] = [renamed(root), renamed(dir)];
    const move = home !== dir && !!ordinary(dir, true, true);
    // There and back: if something holds this folder, nothing has changed yet.
    if (existing && app !== root) { rename(root, app); publish(app, root); }
    if (move) rename(dir, home);
    if (existing && install.data !== home) {
      try { atomic(manifest, { ...install, data: home }); }
      catch (error) { if (move) rename(home, dir); throw error; }
    }
    const old = join(home, former.marker), current = join(home, MARKER);
    const mark = [current, old].find(path => ordinary(path, false, true));
    if (mark) {
      const { app: owned, data: place } = read(mark);
      // The mark still names the folder it was made for: it follows it. Another one is left alone.
      const own = [b, install.data?.toLowerCase()].includes(String(place).toLowerCase());
      if (own && (mark === old || place !== home)) atomic(current, { app: owned, data: home });
      if (own && ordinary(old, false, true)) unlinkSync(old);
    }
    if (existing && app !== root) rename(root, app);
    report(home, 0, app);
  } else {
    if (!existing) stop(11);
    if (op === 'locate') report(dir, 0);
    else {
      ordinary(marker,false);
      const { app, data: owned } = owner(marker);
      // The settings file only exists once a setting has been changed: the database is what makes a library.
      if (app !== a || owned !== b || !existsSync(join(dir, 'db', 'PG_VERSION'))) stop(13);
      const bytes = visit(dir);
      if (op === 'size') report(dir, bytes);
      else if (op === 'remove' && requested === dir) visit(dir,true);
      else stop(13);
    }
  }
} catch (error) {
  console.error('setup', op, error.code ?? error.name);
  process.exitCode = op === 'adopt' && held(error) ? 14 : 11;
}
/** The application speaks the language chosen in the wizard. An old settings file is renamed later, by the host. */
function speak(config) {
  ordinary(config, true, true);
  const names = ['settings.json', former.settings].map(name => join(config, name));
  const file = names.find(path => ordinary(path, false, true)) ?? names[0];
  const settings = existsSync(file) ? read(file) : {};
  if (settings.language === language) return;
  mkdirSync(config, { recursive: true });
  atomic(file, { ...settings, language });
}
