// Programme et données dans des dossiers que l'encodage régional de Windows ne sait pas écrire (ł, 写), avec espaces.
// Usage : node chemins.mjs <programme> <dossier d'essai neuf> <corpus test-assets>
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Hote, PROGRAM, check, finish, until } from './banc.mjs';

const [source, folder, corpus] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} existe déjà`);
const root = `${folder}/Hélène Łuk 写真/programme`;
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
mkdirSync(`${root}/versions/${current}`, { recursive: true });
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
writeFileSync(`${root}/install.json`, JSON.stringify({ current }));
const parts = `${source}/versions/${current}`;
for (const part of readdirSync(parts)) symlinkSync(realpathSync(`${parts}/${part}`), `${root}/versions/${current}/${part}`, 'junction');

const hote = await Hote.create(root, `${folder}/Hélène Łuk 写真/mes données`);
await hote.launch();
await hote.start();
check('pile complète démarrée', (await hote.status()).phase === 'running');
await hote.admin();

const names = {
  'photo été 写真.jpg': 'formats/jpg/el_torcal_rocks.jpg',
  'Łódź.rw2': 'formats/raw/Panasonic/DMC-GH4/4_3.rw2',
  'vidéo ñ.mp4': 'videos/eiffel-tower.mp4',
};
const ids = {};
for (const [name, file] of Object.entries(names)) ids[name] = await hote.upload(`${corpus}/${file}`, name);
for (const [name, id] of Object.entries(ids)) {
  const preview = await until(() => hote.thumbnail(id), 90, 300);
  const asset = await hote.api('GET', `/assets/${id}`);
  const camera = [asset.exifInfo?.make, asset.exifInfo?.model].filter(Boolean).join(' ') || `${asset.exifInfo?.exifImageWidth} px`;
  check(`« ${name} » : aperçu et métadonnées`, preview?.length > 1000 && asset.originalFileName === name && asset.exifInfo?.exifImageWidth > 0, `${camera}, aperçu de ${(preview?.length / 1000).toFixed(0)} Ko`);
}

// Bibliothèque externe, elle aussi sous un nom difficile.
const photos = `${folder}/Hélène Łuk 写真/photos de l'été`;
mkdirSync(photos);
copyFileSync(`${corpus}/formats/jpg/el_torcal_rocks.jpg`, `${photos}/plage 海.jpg`);
const { id: ownerId } = await hote.api('GET', '/users/me');
const library = await hote.api('POST', '/libraries', { ownerId, importPaths: [photos.replaceAll('\\', '/')], name: 'Été' });
await hote.api('POST', `/libraries/${library.id}/scan`);
const found = await until(async () => {
  const { assets } = await hote.api('POST', '/search/metadata', { libraryId: library.id });
  return assets.items[0];
}, 60, 500);
check('bibliothèque externe parcourue', found?.originalFileName === 'plage 海.jpg', found?.originalPath);

const backup = await hote.backUp();
check('sauvegarde', backup.size > 1e6, `${(backup.size / 1e6).toFixed(1)} Mo en ${backup.seconds}`);
await hote.stop();
check('arrêt propre de la base', /database system is shut down/.test(hote.log('postgres')));
await hote.quit();
finish();