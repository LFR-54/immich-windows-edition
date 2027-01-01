// Sources of the GPL, LGPL, MPL and AGPL components shipped with the program, to be attached to each release.
//   node third-party.mjs collect <folder>   downloads what is missing, then writes sizes and digests to third-party.json
//   node third-party.mjs pack <folder> <archive.tar>   checks each file and gathers them, with SOURCES.md
// The list is updated by hand when a component changes: `inventaire.json` gives the versions shipped.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';

const list = new URL('third-party.json', import.meta.url);
const page = new URL('../SOURCES.md', import.meta.url);
const items = JSON.parse(readFileSync(list, 'utf8'));

async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

/** Some sites only give their archives to a browser, but their commits to Git, to be found in the PATH. */
function clone({ git, commit }, file) {
  const folder = mkdtempSync(join(tmpdir(), 'sources-'));
  const run = (...args) => execFileSync('git', ['-C', folder, ...args], { windowsHide: true });
  try {
    run('init', '-q');
    run('fetch', '-q', '--depth', '1', git, commit);
    run('archive', '--format=tar', '-o', file, commit);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

async function collect(folder) {
  mkdirSync(folder, { recursive: true });
  const queue = [...items];
  const worker = async () => {
    for (let item; (item = queue.shift()); ) {
      const file = join(folder, item.file);
      if (!existsSync(file) && item.git) clone(item, resolve(file));
      if (!existsSync(file)) {
        const answer = await fetch(item.url);
        if (!answer.ok) throw Error(`${item.url}: ${answer.status}`);
        await pipeline(Readable.fromWeb(answer.body), createWriteStream(`${file}.part`));
        renameSync(`${file}.part`, file);
      }
      const [size, sha256] = [statSync(file).size, await digest(file)];
      // An archive already known does not change without a decision.
      if (item.sha256 && item.sha256 !== sha256) throw Error(`${item.file} has changed: ${sha256}`);
      Object.assign(item, { size, sha256 });
    }
  };
  await Promise.all(Array.from({ length: 6 }, worker));
  writeFileSync(list, `[\n${items.map((item) => `  ${JSON.stringify(item)}`).join(',\n')}\n]\n`);
  writeFileSync(page, sources());
  console.log(items.length, 'archives,', Math.round(items.reduce((sum, { size }) => sum + size, 0) / 2 ** 20), 'MB');
}

function sources() {
  const rows = items.map(({ name, version, license, used, url }) => `| [${name} ${version}](${url}) | ${license} | ${used} |`);
  return `# Sources

Immich Windows Edition is distributed under the [AGPL-3.0](LICENSE). Each published version gives all its sources, in the same place as the installer.

| What | Where |
|---|---|
| Our code and our patches | This repository. The program also ships a copy, \`licences\\immich-windows-edition-sources.zip\`, which the website offers at the bottom of the page |
| Immich 4.0.1, before our patches | [immich-app/immich, v4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a), and in the archive below |
| GPL, LGPL, MPL and AGPL components | \`sources-tierces.tar\`, attached to the release, or the addresses below |
| The other components | \`licences\\inventaire.json\`, next to the program, gives their version, license and address |

The \`.src.tar.zst\` archives also contain the build recipe and the patches of MSYS2. Those of jellyfin-ffmpeg are in its \`msys2\` folder. The patch and the recipe of walkrs are in [server/walkrs](server/walkrs).

ffmpeg.exe and ffprobe.exe are those published by Jellyfin, unchanged. They contain FDK AAC in the variant approved by Fedora, without the HE-AAC and HE-AAC v2 profiles. Its compatibility with the GPL is accepted by [Red Hat's legal department](https://bugzilla.redhat.com/show_bug.cgi?id=1501522) and disputed by others.

| Component | License | Used for |
|---|---|---|
${rows.join('\n')}

This table is written by \`installer/third-party.mjs\`.
`;
}

async function pack(folder, archive) {
  if (existsSync(archive)) throw Error('The archive already exists.');
  if (readFileSync(page, 'utf8') !== sources()) throw Error('SOURCES.md no longer matches the list.');
  for (const { file, size, sha256 } of items) {
    if (!sha256 || statSync(join(folder, file)).size !== size || (await digest(join(folder, file))) !== sha256) throw Error(`${file} does not match`);
  }
  const tar = join(process.env.SystemRoot, 'System32', 'tar.exe');
  const root = resolve(import.meta.dirname, '..');
  execFileSync(tar, ['-cf', archive, '-C', root, 'SOURCES.md', 'LICENSE', '-C', resolve(folder), ...items.map(({ file }) => file)], { windowsHide: true });
  const inside = execFileSync(tar, ['-tf', archive], { encoding: 'utf8', windowsHide: true }).split(/\r?\n/).filter(Boolean);
  if (inside.length !== items.length + 2) throw Error('Incomplete archive.');
  console.log(archive, inside.length, 'files,', statSync(archive).size, 'bytes,', await digest(archive));
}

const [mode, folder, archive] = process.argv.slice(2);
if (mode === 'collect' && folder) await collect(folder);
else if (mode === 'pack' && folder && archive) await pack(folder, archive);
else throw Error('node third-party.mjs collect <folder> | pack <folder> <archive.tar>');
