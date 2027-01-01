// Sources des composants GPL, LGPL, MPL et AGPL livrés avec le programme, à joindre à chaque publication.
//   node third-party.mjs collect <dossier>   télécharge ce qui manque, puis écrit tailles et empreintes dans third-party.json
//   node third-party.mjs pack <dossier> <archive.tar>   vérifie chaque fichier et les réunit, avec SOURCES.md
// La liste se met à jour à la main quand un composant change : `inventaire.json` donne les versions livrées.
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

/** Certains sites ne donnent leurs archives qu'à un navigateur, mais leurs commits à Git, à prendre dans le PATH. */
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
        if (!answer.ok) throw Error(`${item.url} : ${answer.status}`);
        await pipeline(Readable.fromWeb(answer.body), createWriteStream(`${file}.part`));
        renameSync(`${file}.part`, file);
      }
      const [size, sha256] = [statSync(file).size, await digest(file)];
      // Une archive déjà connue ne change pas sans qu'on l'ait décidé.
      if (item.sha256 && item.sha256 !== sha256) throw Error(`${item.file} a changé : ${sha256}`);
      Object.assign(item, { size, sha256 });
    }
  };
  await Promise.all(Array.from({ length: 6 }, worker));
  writeFileSync(list, `[\n${items.map((item) => `  ${JSON.stringify(item)}`).join(',\n')}\n]\n`);
  writeFileSync(page, sources());
  console.log(items.length, 'archives,', Math.round(items.reduce((sum, { size }) => sum + size, 0) / 2 ** 20), 'Mo');
}

function sources() {
  const rows = items.map(({ name, version, license, used, url }) => `| [${name} ${version}](${url}) | ${license} | ${used} |`);
  return `# Sources

Immich Windows Edition est distribué sous [AGPL-3.0](LICENSE). Chaque version publiée donne toutes ses sources, au même endroit que l'installateur.

| Quoi | Où |
|---|---|
| Notre code et nos correctifs | Ce dépôt. Le programme en livre aussi une copie, \`licences\\immich-windows-edition-sources.zip\`, que le site propose en bas de page |
| Immich 4.0.1, avant nos correctifs | [immich-app/immich, v4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a), et dans l'archive ci-dessous |
| Composants GPL, LGPL, MPL et AGPL | \`sources-tierces.tar\`, joint à la version, ou les adresses ci-dessous |
| Les autres composants | \`licences\\inventaire.json\`, à côté du programme, donne leur version, leur licence et leur adresse |

Les archives \`.src.tar.zst\` contiennent aussi la recette de construction et les correctifs de MSYS2. Celles de jellyfin-ffmpeg sont dans son dossier \`msys2\`. Le correctif et la recette de walkrs sont dans [server/walkrs](server/walkrs).

ffmpeg.exe et ffprobe.exe sont ceux que publie Jellyfin, sans changement. Ils contiennent FDK AAC dans la variante approuvée par Fedora, sans les profils HE-AAC et HE-AAC v2. Sa compatibilité avec la GPL est admise par [le service juridique de Red Hat](https://bugzilla.redhat.com/show_bug.cgi?id=1501522) et discutée par d'autres.

| Composant | Licence | Sert à |
|---|---|---|
${rows.join('\n')}

Ce tableau est écrit par \`installer/third-party.mjs\`.
`;
}

async function pack(folder, archive) {
  if (existsSync(archive)) throw Error('L’archive existe déjà.');
  if (readFileSync(page, 'utf8') !== sources()) throw Error('SOURCES.md ne correspond plus à la liste.');
  for (const { file, size, sha256 } of items) {
    if (!sha256 || statSync(join(folder, file)).size !== size || (await digest(join(folder, file))) !== sha256) throw Error(`${file} ne correspond pas`);
  }
  const tar = join(process.env.SystemRoot, 'System32', 'tar.exe');
  const root = resolve(import.meta.dirname, '..');
  execFileSync(tar, ['-cf', archive, '-C', root, 'SOURCES.md', 'LICENSE', '-C', resolve(folder), ...items.map(({ file }) => file)], { windowsHide: true });
  const inside = execFileSync(tar, ['-tf', archive], { encoding: 'utf8', windowsHide: true }).split(/\r?\n/).filter(Boolean);
  if (inside.length !== items.length + 2) throw Error('Archive incomplète.');
  console.log(archive, inside.length, 'fichiers,', statSync(archive).size, 'octets,', await digest(archive));
}

const [mode, folder, archive] = process.argv.slice(2);
if (mode === 'collect' && folder) await collect(folder);
else if (mode === 'pack' && folder && archive) await pack(folder, archive);
else throw Error('node third-party.mjs collect <dossier> | pack <dossier> <archive.tar>');
