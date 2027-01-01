// Node built-ins only. build.ps1 verifies node.exe before handing over control.
import { checkGuide } from './guide.mjs';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

const { values: opt } = parseArgs({ options: {
  stage: { type: 'string' }, host: { type: 'string' }, server: { type: 'string' }, msys: { type: 'string' },
  dest: { type: 'string' }, panel: { type: 'string' }, version: { type: 'string' }, lock: { type: 'string' },
  nuget: { type: 'string' }, freeze: { type: 'boolean' },
}});
const text = path => readFileSync(path, 'utf8').replace(/^\uFEFF/, '');
const json = path => JSON.parse(text(path));
const sha = data => createHash('sha256').update(data).digest('hex');
const digest = file => sha(readFileSync(file));
const put = (path, data) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, data, { flag: 'wx' });
};
const copy = (src, dst) => {
  mkdirSync(dirname(dst), { recursive: true });
  copyFileSync(src, dst, 1);
};
const win = (s) => s.replaceAll('\\', '/');
const sorted = (a, b) => a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0;
const fingerprint = files => sha(files.sort(sorted).map(([name, hash]) => name + '\0' + hash + '\n').join(''));
const top = import.meta.dirname;
const ver = opt.version;
if (!/^\d+(\.\d+){3}$/.test(ver)) throw Error('version');
const program = 'ImmichWindowsEdition.exe';
const stage = resolve(opt.stage), bundle = resolve(opt.dest), base = join(bundle, 'versions', ver);
const notices = join(bundle, 'licences');
const pinned = opt.freeze ? {} : json(opt.lock);
const seen = {}, inventory = [], dependencies = [], npm = [], msys = new Map(), blobs = [];
const official = 'https://github.com/immich-app/immich/tree/v4.0.1';
const items = {
  host: ['0.1.0', 'AGPL-3.0-only', 'host/Cargo.lock'],
  node: ['26.15.1', 'MIT + third parties', 'https://nodejs.org/dist/v26.15.1/'],
  server: ['4.0.1', 'AGPL-3.0 + third parties', official + '/server'],
  build: ['4.0.1', 'AGPL-3.0 + third parties', official + '/web'],
  postgres: ['19.0', 'PostgreSQL + third parties', 'https://www.enterprisedb.com/download-postgresql-binaries'],
  valkey: ['9.1.5', 'BSD-3-Clause + MSYS2', 'https://github.com/valkey-io/valkey/tree/9.1.5'],
  ffmpeg: ['8.1.3-2', 'GPL-3.0-or-later', 'https://github.com/jellyfin/jellyfin-ffmpeg/releases/tag/v8.1.3-2'],
  ml: ['4.0.1', 'AGPL-3.0 + third parties', official + '/machine-learning'],
};
const guide = join(top, '../docs/guide');
if (opt.panel || existsSync(join(guide, 'index.html'))) {
  checkGuide([...walk(guide)]);
  items.guide = [ver, 'AGPL-3.0', 'docs/guide/'];
}
if (opt.panel) items.panel = [ver, 'AGPL-3.0 + third parties', 'panel/'];
function* walk(root, prefix = '') {
  for (const dirent of readdirSync(join(root, prefix), { withFileTypes: true })) {
    const name = prefix + dirent.name;
    if (dirent.isSymbolicLink()) throw Error('Internal link not allowed ' + name);
    if (dirent.isDirectory()) yield* walk(root, name + '/');
    else if (dirent.isFile()) yield name;
    else throw Error('Special file ' + name);
  }
}
function select(part, name) {
  switch (part) {
    case 'postgres':
      return /^bin\/(pg_dump|pg_restore|pg_ctl|psql|initdb|postgres|vacuumdb)\.exe$/i.test(name)
        || /^bin\/(icudt78|icuin78|icuuc78|libcrypto-3-x64|libiconv-2|libintl-8|liblz4|libpq|libssl-3-x64|libxml2|libzstd|zlib1)\.dll$/i.test(name)
        || /^lib\/(plpgsql|uuid-ossp|unaccent|cube|earthdistance|pg_trgm|vector|dict_snowball|cyrillic|euc\w+|latin2_and_win1250|utf8_and_\w+)\.dll$/i.test(name)
        || /^share\/([^/]+$|(timezone|timezonesets|tsearch_data)\/|extension\/(plpgsql|uuid-ossp|unaccent|cube|earthdistance|pg_trgm|vector)(\.control$|--.*\.sql$))/.test(name);
    case 'node': return name === 'node.exe';
    case 'ffmpeg': return /^ff(mpeg|probe)\.exe$/.test(name);
    case 'valkey': return /^valkey-(server|cli|check-aof|check-rdb)\.exe$|^msys-[^/]+\.dll$/.test(name);
    case 'server':
      if (/(?:^|\/)node_modules\/(?:@esbuild|esbuild|prettier)\/|\.map$/i.test(name)) throw Error('Build tool shipped ' + name);
      return name !== 'PRET.txt';
    default: return true;
  }
}
function check(key, value) {
  seen[key] = value;
  if (!opt.freeze && pinned[key] !== value) throw Error(`Mismatch ${key}: ${value}`);
}
function row(name, version, license, source, hash) {
  return { name, version, license, source, sha256: hash };
}
function licence(src, dst) {
  const name = 'licences/' + win(dst);
  const hash = digest(src);
  blobs.push([name, hash]);
  if (!opt.freeze) copy(src, join(bundle, name));
}
if (!opt.freeze) {
  if (existsSync(bundle)) throw Error('The destination must be new.');
  mkdirSync(join(base, 'v8'), { recursive: true });
}
for (const [part, fields] of Object.entries(items)) {
  const src = realpathSync(part === 'host' ? dirname(opt.host) : part === 'panel' ? opt.panel : part === 'guide' ? guide :
    join(opt.server && ['server','build'].includes(part) ? opt.server : stage, part));
  const names = part === 'host' ? [basename(opt.host)] : walk(src);
  const files = [];
  let before = 0, after = 0;
  for (const name of names) {
    const file = join(src, name), size = statSync(file).size;
    before += size;
    if (!select(part, name)) continue;
    const dest = part === 'host' ? join(bundle, program) : join(part === 'panel' || part === 'guide' ? bundle : base, part, name);
    if (!opt.freeze) copy(file, dest);
    const hash = digest(opt.freeze ? file : dest);
    files.push([part === 'host' ? program : name, hash]);
    after += size;
    if (part === 'node') check('node.exe', hash);
    if (part === 'postgres' && name === 'lib/vector.dll') dependencies.push(row('pgvector', '1.0.0', 'PostgreSQL', 'https://github.com/andreiramani/pgvector_pgsql_windows', hash));
    if (part === 'ml' && name === 'python/python314.dll') dependencies.push(row('CPython', '3.14.11', 'PSF', 'https://www.python.org/ftp/python/3.14.11/', hash));
    if (part === 'server' && name === 'bundled-packages.json') {
      const packages = json(file);
      if (!Array.isArray(packages) || !packages.length) throw Error('No package bundled into the server');
      const notices = text(join(src, 'THIRD-PARTY-NOTICES.txt'));
      for (const pkg of packages) {
        if (!/^[a-f0-9]{64}$/.test(pkg.sha256) || !notices.includes('=== ' + pkg.name + ' ' + pkg.version + ' ===')) {
          throw Error('Notice missing for ' + pkg.name);
        }
        npm.push(row(pkg.name, pkg.version, pkg.license ?? 'see notices',
          pkg.repository ?? 'https://registry.npmjs.org/' + pkg.name, pkg.sha256));
      }
    }
    if (part === 'server' && /(?:^|\/)node_modules\/(?:@[^/]+\/)?[^/]+\/package\.json$/.test(name)) {
      const pkg = json(file);
      npm.push(row(pkg.name, pkg.version, pkg.license ?? 'see package', pkg.repository?.url ?? pkg.repository ?? 'https://registry.npmjs.org/' + pkg.name, hash));
    }
    if ((part === 'server' && name.includes('/@immich/native-core/') || part === 'valkey') && name.endsWith('.dll')) {
      msys.set(basename(name).toLowerCase(), hash);
    }
  }
  if (!files.length) throw Error('Empty ' + part);
  const hash = fingerprint(files);
  check(part, hash);
  inventory.push({ ...row(part, ...fields, hash), before, after, count: files.length });
  console.log(`${part}: ${before} -> ${after} (${files.length} files)`);
}
if (opt.panel) {
  const panel = resolve(opt.panel);
  if (!statSync(join(panel, 'ImmichWindowsEditionPanel.exe')).isFile()) throw Error('Panel program missing');
  const libs = json(join(panel, 'ImmichWindowsEditionPanel.deps.json')).libraries;
  const packages = resolve(opt.nuget || process.env.NUGET_PACKAGES || 'C:/iwe/nuget');
  for (const [component, texts] of [
    ['Microsoft.NETCore.App.Runtime.win-x64', ['LICENSE.TXT', 'THIRD-PARTY-NOTICES.TXT']],
    ['Microsoft.WindowsDesktop.App.Runtime.win-x64', ['LICENSE']],
  ]) {
    const prefix = 'runtimepack.' + component + '/';
    const version = Object.keys(libs).find(key => key.startsWith(prefix))?.slice(prefix.length);
    if (!/^10\.0\.\d+$/.test(version)) throw Error('Unknown self-contained runtime ' + component);
    const id = component.toLowerCase(), folder = join(packages, id, version);
    for (const text of texts) licence(join(folder, text), component + '/' + text + (text === 'LICENSE' ? '.txt' : ''));
    const packageFile = join(folder, id + '.' + version + '.nupkg');
    dependencies.push(row(component, version, 'MIT + third parties', 'https://www.nuget.org/packages/' + component + '/' + version, digest(packageFile)));
  }
}
for (const name of walk(join(top, 'licences'))) licence(join(top, 'licences', name), name);
for (const [src, dst] of [
  ['server/LICENSE','AGPL-3.0.txt'],['node/LICENSE','Node.txt'],['postgres/server_license.txt','PostgreSQL.txt'],
  ['postgres/commandlinetools_3rd_party_licenses.txt','PostgreSQL-tiers.txt'],['valkey/LICENSE-valkey.txt','Valkey.txt'],
  ['ml/python/LICENSE.txt','Python.txt'],
  ['server/THIRD-PARTY-NOTICES.txt','serveur-npm.txt']
]) licence(join(opt.server && src.startsWith('server/') ? opt.server : stage, src),dst);
for (const doc of ['COPYING','CYGWIN_LICENSE']) licence(join(opt.msys,'usr/share/doc/Cygwin',doc),'MSYS2/'+doc+'.txt');
const pac = join(opt.msys,'var/lib/pacman/local');
for (const folder of readdirSync(pac).sort()) {
  const file = join(pac, folder, 'files');
  if (!existsSync(file)) continue;
  const paths = text(file).split(/\r?\n/);
  const matches = paths.filter(p => /^(clang64|usr)\/(bin|lib\/vips-modules-[^/]+)\/.*\.dll$/i.test(p) && msys.has(basename(p).toLowerCase()));
  if (!matches.length) continue;
  const desc = text(join(pac, folder, 'desc')).replaceAll('\r', '');
  const field = key => desc.split('%'+key+'%\n')[1]?.split('\n\n')[0].replaceAll('\n',', ') ?? '';
  const pkg = field('NAME'), version = field('VERSION'), license = field('LICENSE');
  for (const path of matches) {
    const dll = basename(path).toLowerCase();
    if (digest(join(opt.msys, path)) !== msys.get(dll)) continue;
    dependencies.push(row(pkg + '/' + dll, version, license, field('URL'), msys.get(dll)));
    msys.delete(dll);
  }
  for (const path of paths.filter(p => /^(clang64|usr)\/share\/licenses\/.+[^/]$/.test(p))) {
    licence(join(opt.msys,path), 'MSYS2/' + pkg + '/' + path.split('/share/licenses/')[1]);
  }
}
for (const [dll,hash] of msys) dependencies.push(row(dll,'to be identified','to be identified','to be identified',hash));
const wheels = join(top, '../ml/wheels.json');
licence(wheels,'wheels.json');
for (const [name,[url,hash]] of Object.entries(json(wheels))) {
  if (!name.endsWith('.whl')) continue;
  const [pkg,version] = name.split('-');
  const path = join(stage,'ml/python/Lib',pkg+'-'+version+'.dist-info/METADATA');
  const meta = existsSync(path) ? text(path) : '';
  dependencies.push(row(pkg,version,meta.match(/^License(?:-Expression)?: (.+)$/mi)?.[1] ?? 'see .dist-info',url,hash));
}
check('licences', fingerprint(blobs));
npm.sort((a,b) => sorted([a.name + a.sha256],[b.name + b.sha256]));
const noticesJson = JSON.stringify({ inventory, dependencies, npm },null,2)+'\n';
check('inventaire',sha(JSON.stringify({ dependencies, npm })));
if (opt.freeze) put(opt.lock, JSON.stringify(seen,null,2)+'\n');
else {
  for (const key of Object.keys(pinned)) if (!(key in seen)) throw Error('Missing '+key);
  put(join(notices,'inventaire.json'), noticesJson);
}
console.log('DLLs without an exact match in the local MSYS2 database', [...msys.keys()]);
