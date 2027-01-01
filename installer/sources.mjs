// Exécuté par build.ps1 pour le livrable final. N'inclure ni répertoire de travail ni journaux.
// Les empreintes des binaires sont vérifiées par assemble.mjs. Le responsable de version
// identifie le commit de construction et contrôle les fichiers destinés au public.
import { guideFiles, checkGuide } from './guide.mjs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, extname, isAbsolute, join, relative, resolve } from 'node:path';

const [git, bundle, version, revision] = process.argv.slice(2);
const root = resolve(import.meta.dirname, '..');
const upstream = '276e3c4d6ad2090ae82fbd530a3cef6912ecae1a';
const paths = ['server', 'ml', 'host', 'panel', 'installer', 'tests/hote', 'docs/guide', 'SOURCES.md', 'LICENSE'];
const allow = new Set(['.patch', '.mjs', '.ps1', '.json', '.sql', '.md', '.js', '.ts', '.py', '.rs',
  '.ico', '.svg', '.lock', '.toml', '.manifest', '.cs', '.xaml', '.csproj', '.txt', '.iss']);
const gitBytes = (...args) => execFileSync(git, ['-C', root, ...args],
  { windowsHide: true, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, GIT_OPTIONAL_LOCKS: '0' } });
if (!isAbsolute(git) || !isAbsolute(bundle) || !/^\d+(\.\d+){3}$/.test(version) || !/^[0-9a-f]{40}$/.test(revision)) {
  throw Error('Indiquez le SHA Git complet de la construction.');
}
function checkRevision() {
  if (gitBytes('rev-parse', 'HEAD').toString().trim() !== revision ||
      gitBytes('status', '--porcelain=v1', '-uall', '--', ...paths).length) {
    throw Error('HEAD ou les fichiers source ne correspondent pas à la révision de construction.');
  }
}
function checkSource(path, text) {
  // Garde complémentaire à la revue humaine de la liste et du contenu. Ne pas journaliser de secret.
  const patterns = [
    /-----BEGIN (?:OPENSSH |RSA |EC |ENCRYPTED )?PRIVATE KEY-----\r?\n/,
    /(?:^|[\s"'])Bearer [a-z0-9._-]{28,}/im,
    /[A-Za-z]:[\\/]+Users[\\/]+(?!Hélène(?:[\\/]|\x60)|essai[\\/])/i,
    /(?:password|client_secret|access_token|refresh_token)["']?\s*[:=]\s*["'][A-Za-z0-9_~-]{28,}["']/i,
  ];
  const absolute = text.replaceAll('\\', '/').replaceAll('//', '/').toLowerCase();
  const personal = [root, process.env.USERPROFILE, process.env.APPDATA].filter(Boolean)
    .some(folder => absolute.includes(folder.replaceAll('\\', '/').toLowerCase() + '/'));
  if (personal || patterns.some(pattern => pattern.test(text))) throw Error('Donnée à contrôler avant diffusion dans ' + path);
}
checkRevision();
const list = gitBytes('ls-tree', '-r', '-z', 'HEAD', '--', ...paths).toString().split('\0').filter(Boolean);
const names = new Set();
for (const entry of list) {
  const match = /^100(?:644|755) blob ([a-f0-9]{40})\t([^\t\r\n]+)$/.exec(entry);
  if (!match) throw Error('Lien ou type refusé dans les sources.');
  const [, oid, path] = match;
  const name = basename(path);
  const guide = path.startsWith('docs/guide/') && guideFiles.has(path.slice('docs/guide/'.length));
  const logo = /^installer\/images\/(?:grande|petite)\.png$/.test(path);
  const top = path === 'SOURCES.md' || path === 'LICENSE';
  if (!guide && !logo && !top && (!paths.some(part => path.startsWith(part + '/')) || !allow.has(extname(path)) || name.startsWith('.') ||
      /^PLAN\.md$/i.test(name) || /(^|\/)(?:docs|obj|bin|target|node_modules|\.git)\//i.test(path))) {
    throw Error('Fichier hors périmètre ' + path);
  }
  names.add(path);
  const bytes = gitBytes('cat-file', 'blob', oid);
  if (extname(path) === '.png') {
    if (!bytes.subarray(0, 8).equals(Buffer.from('89504e470d0a1a0a', 'hex'))) throw Error('Image invalide ' + path);
  } else if (extname(path) === '.ico') {
    if (!/^host\/assets\/(?:app|failed|paused|running|stopped)\.ico$/.test(path)) throw Error('Icône non revue ' + path);
  } else {
    if (bytes.includes(0)) throw Error('Binaire inattendu ' + path);
    checkSource(path, new TextDecoder('utf-8', { fatal: true }).decode(bytes));
  }
}
checkGuide([...names].filter(name => name.startsWith('docs/guide/')).map(name => name.slice('docs/guide/'.length)));
for (const file of ['server/build.ps1', 'ml/build.ps1', 'host/Cargo.lock', 'panel/ImmichWindowsEditionPanel.csproj',
  'installer/build.ps1', 'installer/sources.mjs', 'tests/hote/banc.mjs']) {
  if (!names.has(file)) throw Error('Fichier absent de HEAD ' + file);
}
// Là où sont aussi les sources des autres composants. Vide tant que le programme n'a pas d'adresse publique.
const feed = /Feed = "(https:\/\/github\.com\/[^/"]+\/[^/"]+)\//.exec(gitBytes('cat-file', 'blob', 'HEAD:panel/Place.cs').toString())?.[1];
const readme = [
  'Sources d’Immich Windows Edition ' + version,
  'Révision de construction ' + revision,
  '',
  'Amont Immich v4.0.1, commit ' + upstream,
  'https://github.com/immich-app/immich/tree/' + upstream,
  'https://github.com/immich-app/immich/archive/' + upstream + '.zip',
  '',
  'Ce dossier contient les modifications Windows et les recettes de construction.',
  'SOURCES.md donne l’adresse des sources des autres composants.',
  ...(feed ? ['Elles sont aussi jointes à cette version : ' + feed + '/releases/tag/' + version] : []),
  'Les correctifs du serveur, du web et du cœur natif se trouvent dans server.',
  'Les adaptations du service de reconnaissance se trouvent dans ml.',
  'Consultez server/README.md, ml/README.md et installer/README.md.',
  'Le superviseur Rust est dans host, le panneau WPF dans panel.',
  'Les bancs de l’hôte sont dans tests/hote et le mode d’emploi dans docs/guide.',
  'Consultez aussi les licences du programme et de ses composants dans le dossier licences de l’installation.',
  '',
].join('\n');
const zip = gitBytes('archive', '--format=zip', '--add-virtual-file=LISEZ-MOI.txt:' + readme, 'HEAD', '--', ...paths);
checkRevision();
if (zip.readUInt32LE(0) !== 0x04034b50 || !zip.subarray(-40).equals(Buffer.from(revision))) throw Error('Archive sans révision vérifiable.');
const file = 'immich-windows-edition-sources.zip';
const targets = [join(bundle, 'licences', file), join(bundle, 'versions', version, 'build', 'www', file)];
for (const target of targets) if (existsSync(target)) throw Error('Archive déjà présente ' + relative(bundle, target));
for (const target of targets) {
  writeFileSync(target, zip, { flag: 'wx', flush: true });
  if (!readFileSync(target).equals(zip)) throw Error('Archive illisible après écriture.');
}
console.log(file, revision, names.size, zip.length, createHash('sha256').update(zip).digest('hex'));
