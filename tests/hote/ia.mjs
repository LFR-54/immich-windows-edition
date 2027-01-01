// IA à la demande : Python démarre à la première analyse, retrouve une photo décrite en français, puis s'arrête.
// Usage : node ia.mjs <programme> <dossier de données neuf> <corpus test-assets> <modèles déjà téléchargés>
import { symlinkSync } from 'node:fs';
import { Hote, check, finish, since, sleep, until } from './banc.mjs';

const [root, data, corpus, models] = process.argv.slice(2);
const hote = await Hote.create(root, data, { ml: { enabled: true, idleMinutes: 1 }, limits: { cpuPercent: 50 } });
symlinkSync(models, `${data}/models`, 'junction');
await hote.launch();
let start = performance.now();
await hote.start();
console.log(`pile prête en ${since(start)}`);
await hote.admin();

const python = () => hote.tree().find((item) => item.name === 'python.exe');
const ml = async () => hote.component(await hote.status(), 'ml');
check('aucun Python au repos', !python() && (await ml())?.running === false);

start = performance.now();
const names = ['albums/nature/prairie_falcon.jpg', 'metadata/faces/portrait.jpg', 'albums/text/craft-beer.jpg'];
const [falcon, portrait] = await Promise.all(names.map((name) => hote.upload(`${corpus}/${name}`)));
check('Python démarre à la première analyse', await until(python, 60), since(start));

const search = async (query) => (await hote.api('POST', '/search/smart', { query })).assets.items.map((item) => item.id);
const found = await until(async () => (await search('un oiseau de proie').catch(() => [])).length === 3, 150, 1000);
const [first] = await search('un oiseau de proie');
check('« un oiseau de proie » trouve le faucon en premier', found && first === falcon, since(start));
const faces = await until(async () => {
  const list = await hote.api('GET', `/faces?id=${portrait}`);
  return list.length > 0 && list.length;
}, 90, 1000);
check('visage détecté sur le portrait', faces, `${faces} visage(s)`);
const text = await until(async () => {
  const { assets } = await hote.api('POST', '/search/metadata', { ocr: 'beer' });
  return assets.items.length === 1;
}, 90, 1000);
check('photo retrouvée par le texte de son étiquette', text);
const { privateMb, running } = await ml();
check('mémoire de l’IA mesurée par l’hôte', running && privateMb > 100 && privateMb < 1500, `${privateMb} Mo`);

start = performance.now();
const gone = await until(async () => !(await ml()).running, 100, 1000);
await sleep(500);
check('Python s’arrête après une minute sans demande', gone && !python(), since(start));
// Immich garde le sens des dernières recherches : seule une question nouvelle a besoin de Python.
start = performance.now();
const [again] = await search('un faucon posé sur une branche');
check('il revient pour une nouvelle recherche', again === falcon && python(), since(start));
// La mémoire manque pendant une pause demandée par l'utilisateur : la raison affichée reste la sienne, mais l'IA se ferme.
await hote.ask({ cmd: 'pause' });
await until(async () => (await hote.status()).paused === 'user', 10);
const still = Boolean(python());
const { totalMb } = (await hote.status()).machine;
start = performance.now();
await hote.save({ limits: { minFreeMb: totalMb } });
const freed = await until(() => !python(), 20);
check('mémoire rare pendant une pause : l’IA se ferme sans attendre', still && freed && (await hote.status()).paused === 'user', since(start));
await hote.save({ limits: { minFreeMb: 1024 } });
await hote.ask({ cmd: 'resume' });
start = performance.now();
await hote.stop();
check('arrêt complet, sans processus oublié', hote.tree().length === 0, since(start));
await hote.quit();
finish();
