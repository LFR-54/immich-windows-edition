import { mkdirSync, readFileSync, readdirSync, copyFileSync, writeFileSync, lstatSync, existsSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join, dirname, relative } from 'node:path';

const [tree, prod, modules, data, output, group] = process.argv.slice(2);
const digest = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const sizes = {server: [0,0], build: [0,0]};
function file(from, name, sha256) {
  if (sha256 && digest(from) !== sha256) throw new Error('Digest mismatch ' + from);
  const target = join(output, name);
  mkdirSync(dirname(target), {recursive: true});
  copyFileSync(from, target);
}
function copy(src, dest, mode, relative = '') {
  const full = join(src, relative);
  const stat = lstatSync(full);
  if (mode === 'npm') {
    if (relative === 'node_modules') return;
    if (/(^|\/)\.(?:bin|pnpm|modules\.yaml|pnpm-workspace-state-v1\.json)$/.test(relative)) return;
    if (/^prebuilds\/(?!win32-x64)/.test(relative)) return;
    if (/(^|\/)(?:__tests__|__mocks__|\.github)$/.test(relative)) return;
  }
  if (stat.isSymbolicLink()) throw new Error('Unexpected link ' + full);
  if (stat.isDirectory()) {
    for (const part of readdirSync(full)) copy(src, dest, mode, relative ? relative + '/' + part : part);
    return;
  }
  if ((mode === 'npm' || mode === 'js') && /(?:\.map|\.d\.[mc]?ts|\.tsbuildinfo)$/i.test(relative)) return;
  if (mode === 'npm' && /(?:^|\/)(?:CHANGELOG|HISTORY)\.md$/i.test(relative)) return;
  file(full, join(dest, relative));
}
for (const name of ['package.json','helmet.json']) file(join(tree,'server',name),'server/app/'+name);
file(join(tree,'LICENSE'),'server/LICENSE');
// Production install is hoisted. Follow only the declared dependencies that
// resolve from each package, including nested versions and installed optionals.
// These edges only install native bindings or report an installation. The .node files
// are already in the release. Preserve the loaders and recheck each edge on upgrades.
const installOnly = new Map([
  ['bcrypt@6.0.0', 'node-addon-api'],
  ['swagger-ui-dist@5.35.0', '@scarf/scarf'],
]);
const skipped = new Set();
const packages = new Set();
function dependency(parent, name, optional = false) {
  if (!/^(?:@[\w.-]+\/)?[\w.-]+$/.test(name) || name.includes('..')) throw Error('Bad dependency '+name);
  let pkg;
  for (let folder=parent;;folder=dirname(folder)) {
    const candidate=join(folder,'node_modules',name);
    if (existsSync(join(candidate,'package.json'))) { pkg=candidate; break; }
    if (folder===prod || dirname(folder)===folder) break;
  }
  if (!pkg) {
    if (optional) return;
    throw Error('Unresolved production dependency '+name+' from '+parent);
  }
  if (packages.has(pkg)) return;
  if (lstatSync(pkg).isSymbolicLink()) throw Error('Unexpected package link '+pkg);
  const manifest=JSON.parse(readFileSync(join(pkg,'package.json'),'utf8'));
  if (manifest.name!==name || /^(?:esbuild|@esbuild\/.*|prettier)$/.test(name)) throw Error('Unexpected package '+name);
  packages.add(pkg);
  const options = manifest.optionalDependencies ?? {};
  for (const dep of Object.keys({...manifest.dependencies, ...options, ...manifest.peerDependencies}).sort()) {
    const owner = manifest.name + '@' + manifest.version;
    if (installOnly.get(owner) === dep) {
      skipped.add(owner);
      continue;
    }
    dependency(pkg, dep, Object.hasOwn(options,dep) || manifest.peerDependenciesMeta?.[dep]?.optional === true);
  }
}
const external = JSON.parse(readFileSync(join(group,'external.json'),'utf8'));
for (const name of external) {
  if (name!=='@immich/native-core' && name!=='@immich/walkrs') dependency(prod,name);
}
for (const [owner, dep] of installOnly) {
  if (!skipped.has(owner)) throw Error('Review installation dependencies after updating ' + owner);
  if ([...packages].some(pkg => pkg.replaceAll('\\', '/').endsWith('/node_modules/' + dep))) {
    throw Error('Unexpected runtime dependency on ' + dep);
  }
}
for (const pkg of [...packages].sort()) copy(pkg,join('server',relative(prod,pkg)),'npm');
for (const asset of ['socket.io/client-dist','@grpc/grpc-js/proto','fluent-ffmpeg/lib/presets']) {
  copy(join(prod,'node_modules',asset),join('server/node_modules',asset),'npm');
}
copy(join(group,'app'),'server/app','js');
copy(join(group,'windows'),'server/windows','js');
copy(join(group,'chunks'),'server/chunks','js');
for (const name of ['THIRD-PARTY-NOTICES.txt','bundled-packages.json']) file(join(group,name),'server/'+name);
file(join(import.meta.dirname,'../windows/preload.mjs'),'server/windows/preload.mjs');
copy(join(modules,'native'),'server/node_modules/@immich/native-core');
copy(join(modules,'walkrs'),'server/node_modules/@immich/walkrs','js');
file(join(import.meta.dirname,'../bootstrap.sql'),'server/bootstrap.sql');
copy(join(tree,'web/build'),'build/www');
const resources = JSON.parse(readFileSync(new URL('./resources.json', import.meta.url)));
for (const [name, hash] of Object.entries(resources)) file(join(data,name),'build/'+name,hash);
const versions = {sources:[{name:'ffmpeg',version:'8.1.3-2 Jellyfin'},{name:'libvips',version:'8.19.0'}],packages:[]};
writeFileSync(join(output,'build/build-lock.json'), JSON.stringify(versions,null,2)+'\n');
for (const [root, counts] of Object.entries(sizes)) {
  for (const item of readdirSync(join(output,root),{recursive: true, withFileTypes:true})) {
    if (item.isSymbolicLink()) throw new Error('Link in output ' + item.name);
    if (!item.isFile()) continue;
    const path = join(item.parentPath,item.name);
    counts[0]++;
    counts[1] += lstatSync(path).size;
    if (/\.(js|mjs|cjs|json|yaml|cmd|ps1)$/.test(item.name) &&
        /C:[\\/]+iwe[\\/]+(?:astra|build|src)[\\/]/i.test(readFileSync(path,'utf8'))) throw new Error('Build path in ' + path);
  }
  console.log(root, counts[0], 'files',counts[1],'bytes');
}
