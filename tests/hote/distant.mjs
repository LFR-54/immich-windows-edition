// Une bibliothèque sur un vrai lecteur distant (RaiDrive, NAS) : durées, place prise par le cache du lecteur, originaux
// intacts. Rien n'est écrit sur ce lecteur. Choisir un petit dossier : chaque JPEG y est lu en entier, une fois.
// Usage : node distant.mjs <programme> <dossier de données neuf> <dossier du lecteur> [dossier du cache du lecteur]
import { readdirSync, statSync } from 'node:fs';
import { basename, extname, join, resolve } from 'node:path';
import { Hote, check, finish, need, since, until } from './banc.mjs';

const MOST = 200;
const [root, data, given, cache] = process.argv.slice(2);
const folder = resolve(given);

/** Nom, taille, place prise et date de chaque fichier, sans en ouvrir aucun. */
const inventory = (from) =>
  readdirSync(from, { recursive: true, withFileTypes: true }).flatMap((entry) => {
    const path = join(entry.parentPath, entry.name);
    // Un cache change pendant qu'on le parcourt.
    const found = entry.isFile() && statSync(path, { throwIfNoEntry: false });
    return found ? [{ path, size: found.size, used: found.blocks * 512, modified: found.mtimeMs }] : [];
  });
/** Ce qui ne doit pas changer. La place prise, elle, dépend de ce que le lecteur a déjà téléchargé. */
const state = (files) => files.map(({ path, size, modified }) => `${path}|${size}|${modified}`).sort().join('\n');
const total = (files, key = 'size') => files.reduce((sum, file) => sum + file[key], 0);
const megabytes = (bytes) => `${(bytes / 1e6).toFixed(1)} Mo`;

const before = inventory(folder);
need(`petit dossier, ${MOST} fichiers au plus`, before.length > 0 && before.length <= MOST, `${before.length} fichiers, ${megabytes(total(before))}`);

const hote = await Hote.create(root, data, { limits: { cpuPercent: 50 } });
await hote.launch();
await hote.start();
await hote.admin();
await until(() => /Geodata import completed/.test(hote.log('microservices')), 120);

const types = await hote.api('GET', '/server/media-types');
const known = new Set([...types.image, ...types.video]);
const media = before.filter(({ path }) => known.has(extname(path).toLowerCase()) && !basename(path).startsWith('._'));
const { id: ownerId } = await hote.api('GET', '/users/me');
const library = await hote.api('POST', '/libraries', { ownerId, name: 'Essai distant', importPaths: [folder] });
const assets = async () => (await hote.api('POST', '/search/metadata', { libraryId: library.id, size: 1000 })).assets.items;

/** Mesure une opération : sa durée, et ce que le lecteur a gardé de ce qu'il a téléchargé. */
const measure = async (action) => {
  const start = performance.now();
  const from = cache && total(inventory(cache), 'used');
  const result = await action();
  const kept = cache && total(inventory(cache), 'used') - from;
  return { result, text: since(start) + (cache ? `, ${megabytes(kept)} de plus dans le cache` : '') };
};

/** Analyse la bibliothèque et attend la fin des traitements : plus rien à faire, trois fois de suite. */
const scan = async () => {
  const finished = () => hote.log('microservices').split('Finished scan of library').length;
  const scans = finished();
  await hote.api('POST', `/libraries/${library.id}/scan`);
  if (!(await until(() => finished() > scans, 900, 500))) return false;
  let quiet = 0;
  return until(async () => {
    const { active, waiting } = (await hote.status()).queues;
    quiet = active + waiting > 0 ? 0 : quiet + 1;
    return quiet === 3;
  }, 3600, 3000);
};

const first = await measure(scan);
check('première analyse menée au bout', first.result, `${media.length} fichiers, ${megabytes(total(media))} : ${first.text}`);
const items = await assets();
check('toutes les photos et vidéos retrouvées', items.length === media.length, `${items.length} sur ${media.length}`);
const missing = [];
for (const { id, originalFileName } of items) if (!(await hote.thumbnail(id))) missing.push(originalFileName);
check('un aperçu pour chacune', missing.length === 0, missing.join(', '));

/** Lit un morceau d'un original, comme le fait un navigateur. */
const read = async (path, from, length) => {
  const range = `bytes=${from}-${from + length - 1}`;
  const response = await fetch(`http://127.0.0.1:${hote.port}/api/assets/${path}`, { headers: { authorization: `Bearer ${hote.token}`, range } });
  return (await response.arrayBuffer()).byteLength === length;
};
const longest = media.filter(({ path }) => types.video.includes(extname(path).toLowerCase())).sort((a, b) => b.size - a.size)[0];
const film = longest && items.find(({ originalPath }) => resolve(originalPath).toLowerCase() === longest.path.toLowerCase());
if (film && longest.size > 4e6) {
  for (const [label, from] of [['au début', 0], ['au milieu', Math.floor(longest.size / 2)]]) {
    const { result, text } = await measure(() => read(`${film.id}/video/playback`, from, 1e6));
    check(`vidéo de ${megabytes(longest.size)} ouverte ${label}`, result, text);
  }
}

const second = await measure(scan);
check('seconde analyse : rien à refaire', second.result && (await assets()).length === items.length, second.text);
await hote.stop();
check('originaux intacts, aucun fichier ajouté', state(inventory(folder)) === state(before));
await hote.quit();
finish();
