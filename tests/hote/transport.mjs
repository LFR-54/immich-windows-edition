// Changement d'ordinateur : export chiffré, import, avec puis sans les photos. Puis base détruite et reconstruite.
// Usage : node transport.mjs <programme> <dossier de données neuf> <corpus test-assets>
import { cpSync, existsSync, readFileSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { Hote, check, finish, until } from './banc.mjs';

const [root, data, corpus] = process.argv.slice(2);
const hote = await Hote.create(root, data);
await hote.launch();
await hote.start();
await hote.admin();
await hote.album('Vacances');
const photo = `${corpus}/formats/jpg/el_torcal_rocks.jpg`;
const id = await hote.upload(photo);
await until(() => hote.thumbnail(id), 90, 300);
const backup = await hote.backUp();

const file = `${hote.data}/tmp/transport.iwe`;
const passphrase = "phrase d'essai assez longue";
await hote.ask({ cmd: 'export', name: backup.name, file, passphrase });
check('base invisible dans l’export', !readFileSync(file).includes('PGDMP'), `${(readFileSync(file).length / 1e6).toFixed(1)} Mo`);
await hote.stop();

/** Restaure l'export dans une installation neuve et rend son état. */
const moveTo = async (suffix, prepare) => {
  const other = await Hote.create(root, `${data} ${suffix}`);
  prepare(other);
  await other.launch();
  const refused = await other.ask({ cmd: 'import', file, passphrase: 'une autre phrase longue' }).catch((error) => error.message);
  check('mauvaise phrase refusée', typeof refused === 'string' && refused.includes('phrase secrète'), refused);
  const name = await other.ask({ cmd: 'import', file, passphrase });
  const result = await other.outcome({ cmd: 'restore', name });
  other.token = hote.token;
  check('même compte, mêmes albums', result.good && (await other.albums()) === 'Vacances', `${result.text} (${result.seconds})`);
  return other;
};
const whole = await moveTo('bis', (other) => cpSync(`${hote.data}/media`, `${other.data}/media`, { recursive: true }));
const response = await fetch(`http://127.0.0.1:${whole.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${whole.token}` } });
const original = Buffer.from(await response.arrayBuffer());
check('photo et aperçu retrouvés, dossier media recopié', original.equals(readFileSync(photo)) && (await whole.thumbnail(id))?.length > 1000, `${original.length} octets identiques`);
await whole.quit();
const bare = await moveTo('ter', () => {});
check('sans les photos : le serveur ouvre quand même et le dit', (await bare.status()).notice.text.includes('media'));
await bare.quit();

// Port de la base pris par un autre programme : la base saine ne doit pas bouger.
const { ports } = JSON.parse(readFileSync(`${data}/config/vitrine.json`, 'utf8'));
const asides = () => readdirSync(data).filter((name) => name.startsWith('db.'));
const refuse = async () => {
  const before = (await hote.status()).notice?.text;
  await hote.ask({ cmd: 'restore', name: backup.name });
  return until(async () => {
    const status = await hote.status();
    return status.notice?.text !== before && status.phase === 'failed' && status;
  }, 60, 100);
};
const blocker = createServer().listen(ports.postgres, '127.0.0.1');
let status = await refuse();
check('port occupé : restauration refusée, rien de déplacé', status.blockedRestore === backup.name && !status.notice.good && asides().length === 0, status.notice.text);
await new Promise((done) => blocker.close(done));
await hote.start();
check('la base d\'origine répond ensuite', (await hote.albums()) === 'Vacances');
await hote.stop();

renameSync(`${data}/db`, `${data}/ailleurs`);
await hote.ask({ cmd: 'start' });
status = await hote.phase('failed', 30);
check('base disparue : jamais remplacée en silence par une base vide', status.message.includes('disparu') && !existsSync(`${data}/db`), status.message);
renameSync(`${data}/ailleurs`, `${data}/db`);

rmSync(`${data}/db/global/pg_control`);
await hote.ask({ cmd: 'start' });
status = await hote.phase('failed', 60);
check('base détruite : panne signalée', status.message.length > 0, status.message.slice(0, 160));
status = await refuse();
check('base détruite : restauration refusée sans accord explicite', status.blockedRestore === backup.name && asides().length === 0);
const result = await hote.outcome({ cmd: 'restore', name: backup.name, replace: true });
check('avec cet accord, base reconstruite depuis la sauvegarde', result.good && (await hote.albums()) === 'Vacances', `${result.text} (${result.seconds})`);
check('base abîmée gardée de côté, jamais effacée', asides().length === 1 && asides()[0].startsWith('db.illisible-'), asides().join(', '));
await hote.quit();
finish();