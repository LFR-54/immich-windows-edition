// Sauvegarde, restauration, coupure en pleine restauration, sauvegarde abîmée, réglages seuls, autre dossier.
// Usage : node sauvegardes.mjs <programme> <dossier de données neuf> <corpus test-assets>
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, truncateSync, unlinkSync, writeFileSync } from 'node:fs';
import { Hote, check, finish, kill, need, since, sleep, until } from './banc.mjs';

const [root, data, corpus] = process.argv.slice(2);
const hote = await Hote.create(root, data, { limits: { cpuPercent: 33 } });
await hote.launch();
await hote.start();
await hote.admin();

const ids = [];
for (const file of ['formats/jpg/el_torcal_rocks.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2']) {
  ids.push(await hote.upload(`${corpus}/${file}`));
}
const previews = async () => (await Promise.all(ids.map((id) => hote.thumbnail(id)))).every(Boolean);
const start = performance.now();
need('aperçus prêts avant la sauvegarde', await until(previews, 240, 500), since(start));
await hote.album('Avant');

const first = await hote.backUp();
check('sauvegarde pendant que le serveur tourne', first.reason === 'manual' && first.size > 1e6, `${(first.size / 1e6).toFixed(1)} Mo en ${first.seconds}`);
check('aucun mot de passe interne dans la sauvegarde', first.files.every(({ name }) => !name.includes('secrets')), first.files.map(({ name }) => name).join(', '));

await hote.album('Après');
let result = await hote.outcome({ cmd: 'restore', name: first.name });
check("base remise dans son état d'avant", result.good && (await hote.albums()) === 'Avant', `${result.text} (${result.seconds})`);
check('photos et session intactes', await previews());
check('copie de sécurité prise avant la restauration', (await hote.backups()).some((backup) => backup.reason === 'safety'));

// Coupure brutale pendant que la base est remplacée, puis relance immédiate.
await hote.album('Témoin');
await hote.ask({ cmd: 'restore', name: first.name });
const marker = `${data}/db/vitrine.restauration`;
const started = await until(() => existsSync(marker), 60, 5);
await sleep(400);
const cut = started && existsSync(marker);
kill(hote.host.pid);
await hote.exited;
await hote.launch();
await hote.start();
check("restauration coupée en plein milieu : base d'origine intacte", cut && (await hote.albums()) === 'Avant, Témoin', await hote.albums());

// Un seul bit changé suffit à refuser une sauvegarde.
const dump = `${data}/backups/${first.name}/base.dump`;
const bytes = readFileSync(dump);
bytes[bytes.length >> 1] ^= 1;
writeFileSync(dump, bytes);
const services = hote.services();
result = await hote.outcome({ cmd: 'restore', name: first.name });
check('sauvegarde abîmée refusée sans rien arrêter', !result.good && hote.services() === services && (await hote.albums()) === 'Avant, Témoin', result.text);

const second = await hote.backUp();
await hote.save({ limits: { cpuPercent: 55 }, language: 'en' });
const { settingsChanges } = await hote.status();
result = await hote.outcome({ cmd: 'restore', name: second.name, database: false, settings: true });
const settings = await hote.ask({ cmd: 'settings' });
const written = JSON.parse(readFileSync(`${data}/config/vitrine.json`, 'utf8'));
check('réglages seuls remis en place', result.good && settings.limits.cpuPercent === 33 && written.limits.cpuPercent === 33, `${settings.limits.cpuPercent} %`);
const restored = await hote.status();
check('le compte rendu est dans la langue remise en place', restored.language === 'fr' && /remise en place/.test(result.text), result.text);
check('le panneau sait que les réglages ont changé', restored.settingsChanges === settingsChanges + 1, `${settingsChanges} puis ${restored.settingsChanges}`);

await hote.ask({ cmd: 'delete-backup', name: second.name });
const left = await hote.backups();
check('sauvegarde effacée sur demande seulement', left.length > 0 && !left.some((backup) => backup.name === second.name), `${left.length} restantes`);
// Un autre dossier de sauvegardes : ce que l'on savait de l'ancien ne dit rien du nouveau.
const last = async () => (await hote.status()).backup.last;
const known = await until(last, 10, 100);
const free = 'QRSTUV'.split('').find((letter) => !existsSync(`${letter}:/`));
const refusal = await hote.save({ backup: { folder: `${free}:/Sauvegardes` } }).then(() => '', (error) => error.message);
check('un lecteur qui n’est pas un disque de ce PC est refusé', /disque de ce PC/.test(refusal) && (await last()) === known, refusal);
const other = `${data}-sauvegardes`;
mkdirSync(other);
await hote.save({ backup: { folder: other } });
check('dossier changé : aucune sauvegarde annoncée', await until(async () => !(await last()), 10, 50));
const third = await hote.backUp();
check('la suivante se fait dans le nouveau', existsSync(`${other}/${third.name}/base.dump`) && Boolean(await last()), third.name);
await hote.save({ backup: { folder: null } });
check('retour à l’ancien : sa dernière date revient', await until(async () => (await last()) === left[0].created, 10, 50), `${await last()}, attendu ${left[0].created}`);

// Remettre les réglages change aussi de dossier, et arrête la copie lancée vers un autre.
const cloud = `${data}-cloud`;
mkdirSync(cloud);
const fourth = await hote.backUp();
await hote.save({ copy: { folder: cloud } });
closeSync(openSync(`${data}/media/library/gros.bin`, 'w'));
truncateSync(`${data}/media/library/gros.bin`, 4 * 2 ** 30);
await hote.ask({ cmd: 'copy' });
need('une copie est en cours', await until(async () => (await hote.status()).copy.running, 10, 20));
result = await hote.outcome({ cmd: 'restore', name: fourth.name, database: false, settings: true });
const { copy } = await hote.status();
check('réglages remis sans dossier de copie : elle s’arrête', result.good && !copy.running && !copy.last && !(await hote.ask({ cmd: 'settings' })).copy.folder, JSON.stringify(copy));
unlinkSync(`${data}/media/library/gros.bin`);

await hote.quit();
finish();