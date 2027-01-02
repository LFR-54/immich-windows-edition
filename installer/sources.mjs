// Run by build.ps1 for the final deliverable. Include neither a work folder nor logs.
// The digests of the binaries are checked by assemble.mjs. Whoever is in charge of the version
// identifies the build commit and checks the files meant for the public.
import { guideFiles, checkGuide } from './guide.mjs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, extname, isAbsolute, join, relative, resolve } from 'node:path';

const [git, bundle, version, revision] = process.argv.slice(2);
const root = resolve(import.meta.dirname, '..');
const upstream = '276e3c4d6ad2090ae82fbd530a3cef6912ecae1a';
const paths = ['server', 'ml', 'host', 'panel', 'installer', 'tests/host', 'docs/guide', 'SOURCES.md', 'LICENSE'];
const allow = new Set(['.patch', '.mjs', '.ps1', '.json', '.sql', '.md', '.js', '.ts', '.py', '.rs',
  '.ico', '.svg', '.lock', '.toml', '.manifest', '.cs', '.xaml', '.csproj', '.txt', '.iss']);
const gitBytes = (...args) => execFileSync(git, ['-C', root, ...args],
  { windowsHide: true, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, GIT_OPTIONAL_LOCKS: '0' } });
if (!isAbsolute(git) || !isAbsolute(bundle) || !/^\d+(\.\d+){3}$/.test(version) || !/^[0-9a-f]{40}$/.test(revision)) {
  throw Error('Give the full Git SHA of the build.');
}
function checkRevision() {
  if (gitBytes('rev-parse', 'HEAD').toString().trim() !== revision ||
      gitBytes('status', '--porcelain=v1', '-uall', '--', ...paths).length) {
    throw Error('HEAD or the source files do not match the build revision.');
  }
}
function checkSource(path, text) {
  // Extra safeguard on top of the human review of the list and the content. Do not log any secret.
  const patterns = [
    /-----BEGIN (?:OPENSSH |RSA |EC |ENCRYPTED )?PRIVATE KEY-----\r?\n/,
    /(?:^|[\s"'])Bearer [a-z0-9._-]{28,}/im,
    /[A-Za-z]:[\\/]+Users[\\/]+(?!Hélène(?:[\\/]|\x60)|essai[\\/])/i,
    /(?:password|client_secret|access_token|refresh_token)["']?\s*[:=]\s*["'][A-Za-z0-9_~-]{28,}["']/i,
  ];
  const absolute = text.replaceAll('\\', '/').replaceAll('//', '/').toLowerCase();
  const personal = [root, process.env.USERPROFILE, process.env.APPDATA].filter(Boolean)
    .some(folder => absolute.includes(folder.replaceAll('\\', '/').toLowerCase() + '/'));
  if (personal || patterns.some(pattern => pattern.test(text))) throw Error('Data to check before release in ' + path);
}
checkRevision();
const list = gitBytes('ls-tree', '-r', '-z', 'HEAD', '--', ...paths).toString().split('\0').filter(Boolean);
const names = new Set();
for (const entry of list) {
  const match = /^100(?:644|755) blob ([a-f0-9]{40})\t([^\t\r\n]+)$/.exec(entry);
  if (!match) throw Error('Link or type refused in the sources.');
  const [, oid, path] = match;
  const name = basename(path);
  const guide = path.startsWith('docs/guide/') && guideFiles.has(path.slice('docs/guide/'.length));
  const logo = /^installer\/images\/(?:dark|light|logo)\.png$/.test(path);
  const top = path === 'SOURCES.md' || path === 'LICENSE';
  if (!guide && !logo && !top && (!paths.some(part => path.startsWith(part + '/')) || !allow.has(extname(path)) || name.startsWith('.') ||
      /^PLAN\.md$/i.test(name) || /(^|\/)(?:docs|obj|bin|target|node_modules|\.git)\//i.test(path))) {
    throw Error('File out of scope ' + path);
  }
  names.add(path);
  const bytes = gitBytes('cat-file', 'blob', oid);
  if (extname(path) === '.png') {
    if (!bytes.subarray(0, 8).equals(Buffer.from('89504e470d0a1a0a', 'hex'))) throw Error('Invalid image ' + path);
  } else if (extname(path) === '.ico') {
    if (!/^host\/assets\/(?:app|failed|paused|running|stopped)\.ico$/.test(path)) throw Error('Icon not reviewed ' + path);
  } else {
    if (bytes.includes(0)) throw Error('Unexpected binary ' + path);
    checkSource(path, new TextDecoder('utf-8', { fatal: true }).decode(bytes));
  }
}
checkGuide([...names].filter(name => name.startsWith('docs/guide/')).map(name => name.slice('docs/guide/'.length)));
for (const file of ['server/build.ps1', 'ml/build.ps1', 'host/Cargo.lock', 'panel/ImmichWindowsEditionPanel.csproj',
  'installer/build.ps1', 'installer/sources.mjs', 'tests/host/bench.mjs']) {
  if (!names.has(file)) throw Error('File missing from HEAD ' + file);
}
// Where the sources of the other components are too. Empty as long as the program has no public address.
const feed = /Feed = "(https:\/\/github\.com\/[^/"]+\/[^/"]+)\//.exec(gitBytes('cat-file', 'blob', 'HEAD:panel/Place.cs').toString())?.[1];
const readme = [
  'Sources of Immich Windows Edition ' + version,
  'Build revision ' + revision,
  '',
  'Upstream Immich v4.0.1, commit ' + upstream,
  'https://github.com/immich-app/immich/tree/' + upstream,
  'https://github.com/immich-app/immich/archive/' + upstream + '.zip',
  '',
  'This folder holds the Windows changes and the build recipes.',
  'SOURCES.md gives the address of the sources of the other components.',
  ...(feed ? ['They are also attached to this version: ' + feed + '/releases/tag/' + version] : []),
  'The patches of the server, the website and the native core are in server.',
  'The adaptations of the recognition service are in ml.',
  'See server/README.md, ml/README.md and installer/README.md.',
  'The Rust supervisor is in host, the WPF panel in panel.',
  'The benches of the host are in tests/host and the user guide in docs/guide.',
  'See also the licenses of the program and its components in the licences folder of the installation.',
  '',
].join('\n');
const zip = gitBytes('archive', '--format=zip', '--add-virtual-file=README.txt:' + readme, 'HEAD', '--', ...paths);
checkRevision();
if (zip.readUInt32LE(0) !== 0x04034b50 || !zip.subarray(-40).equals(Buffer.from(revision))) throw Error('Archive without a verifiable revision.');
const file = 'immich-windows-edition-sources.zip';
const targets = [join(bundle, 'licences', file), join(bundle, 'versions', version, 'build', 'www', file)];
for (const target of targets) if (existsSync(target)) throw Error('Archive already present ' + relative(bundle, target));
for (const target of targets) {
  writeFileSync(target, zip, { flag: 'wx', flush: true });
  if (!readFileSync(target).equals(zip)) throw Error('Archive unreadable after writing.');
}
console.log(file, revision, names.size, zip.length, createHash('sha256').update(zip).digest('hex'));
