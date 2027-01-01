// Executed only by the per-user installer with its own Node runtime.
// No network or optional package. Do not follow junctions during inspection or removal.
import { closeSync, existsSync, fsyncSync, lstatSync, mkdirSync, openSync, readFileSync, readdirSync, renameSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, parse, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';

const [op, rootArg, requested, version, response] = process.argv.slice(2);
const root = resolve(rootArg);
const manifest = join(root, 'install.json');
const read = path => JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
const stop = code => process.exit(code);
const program = 'ImmichWindowsEdition';
// Name of the program up to 4.0.1.3.
const former = 'Vitrine.exe';
// The first five releases were written 4.0.1-5: one of them may be the version installed.
const shape = /^\d+\.\d+\.\d+[.-]\d+$/;
function ordinary(path, directory, optional = false) {
  // existsSync suit le lien et peut manquer une jonction dont la cible est indisponible.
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
/** An antivirus reading the target for an instant must not fail the installation once its files are copied. */
function publish(from, to) {
  for (let left = 100; ; left--) {
    try { return renameSync(from, to); }
    catch (error) {
      if (!left || !['EACCES', 'EBUSY', 'EPERM'].includes(error.code)) throw error;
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
  publish(tmp, path);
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
function report(data, size = 0) {
  writeFileSync(response, '\uFEFF' + data + '\r\n' + String(size) + '\r\n', 'utf8');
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
function compare(a, b) {
  if (!shape.test(a) || !shape.test(b)) stop(11);
  const x = a.split(/[.-]/).map(Number), y = b.split(/[.-]/).map(Number);
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
}
function inside(a, b) {
  return a === b || a.startsWith(b + '\\');
}
try {
  parents(root);
  const existing = !!ordinary(manifest, false, true);
  const install = existing ? read(manifest) : {};
  if (existing && (!shape.test(install.current) || typeof install.data !== 'string')) stop(11);
  const data = existing ? install.data : requested;
  if (!/^[a-z]:[\\/][^:*?"<>|\r\n]+$/i.test(data) || /(^|[\\/])(\.\.?|[^\\/]*[ .])([\\/]|$)/.test(data)) stop(13);
  const dir = resolve(data);
  const a = root.toLowerCase(), b = dir.toLowerCase();
  if (inside(a,b) || inside(b,a) || dirname(root) === root || dirname(dir) === dir) stop(13);
  parents(dir);
  const marker = join(dir,'.vitrine-install.json');
  const copying = join(root, 'setup', 'copie.txt');
  if (op === 'inspect' || op === 'check' || op === 'commit') {
    if (!shape.test(version)) stop(11);
    // Une mise à jour en attente ou à l'essai cède la place à une plus récente. Si l'essai avait commencé, l'hôte remet
    // d'abord la version et la base d'avant, puis prend celle-ci.
    if (existing && compare(version, install.pending ?? install.current) < 0) stop(10);
    if (op !== 'commit') {
      // Ne jamais supprimer un dossier préexistant qui ne provient pas de l'installation.
      // L'assistant efface les anciennes DLL du panneau après quit, avant de déposer les nouvelles.
      for (const file of [program + '.exe', program + '.new', former]) ordinary(join(root, file), false, true);
      ordinary(join(root, 'versions'), true, true);
      // Écrit par la copie, donc après ce contrôle, et retiré par « commit » : ces dossiers sont alors les nôtres.
      ordinary(join(root, 'setup'), true, true);
      const interrupted = !!ordinary(copying, false, true) && readFileSync(copying, 'utf8').startsWith('Immich Windows Edition');
      for (const name of ['panel', 'guide', 'setup', 'licences', join('versions', version)]) {
        const path = join(root, name);
        if (!ordinary(path, true, true)) continue;
        if (!existing && !interrupted && (name === 'panel' || name === 'guide')) stop(13);
        visit(path);
      }
      report(dir);
    } else {
      mkdirSync(dir, { recursive: true });
      // Only a previously empty directory, or one containing just the supplied
      // test configuration, can be opted into deletion at uninstall time.
      // A library kept by an uninstall follows the application to its new folder.
      const content = readdirSync(dir);
      const { app, data: owned } = ordinary(marker, false, true) ? owner(marker) : {};
      const moved = owned === b && app !== a && gone(app);
      if (moved || !content.length || (content.length === 1 && content[0] === 'config' &&
          ordinary(join(dir,'config'),true) && readdirSync(join(dir,'config')).every(name => name === 'vitrine.json'))) {
        atomic(marker, { app: root, data: dir });
      }
      const staged = join(root, program + '.new');
      ordinary(staged,false);
      publish(staged,join(root, program + '.exe'));
      // Un essai interrompu revient d'abord à la version d'avant : c'est d'elle que l'on part.
      const pending = (install.trial ? install.previous : install.current) === version ? undefined : version;
      if (!existing) atomic(manifest, { current: version, data: dir });
      else if (install.pending !== pending) atomic(manifest, { ...install, pending });
      if (ordinary(copying, false, true)) unlinkSync(copying);
    }
  } else {
    if (!existing) stop(11);
    if (op === 'locate') report(dir);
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
  process.exitCode = 11;
}
