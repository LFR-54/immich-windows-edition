// Mises à jour réelles : version saine, retour à la précédente, version qui détruit la base, traitements en panne,
// coupure pendant l'essai.
// Usage : node maj.mjs <programme> <dossier d'essai neuf>
// Les versions d'essai partagent les composants du programme par des liens ; seul le lanceur change.
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Hote, PROGRAM, check, finish, kill, since, until } from './banc.mjs';

const [source, folder] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} existe déjà`);
const root = `${folder}/programme`;
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
const parts = `${source}/versions/${current}`;
mkdirSync(`${root}/versions`, { recursive: true });
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);

/** Version faite de liens, avec un lanceur modifié si `sabotage` est donné. */
function makeVersion(name, sabotage) {
  const target = `${root}/versions/${name}`;
  mkdirSync(target);
  for (const part of readdirSync(parts)) {
    if (part !== 'server' || !sabotage) symlinkSync(realpathSync(`${parts}/${part}`), `${target}/${part}`, 'junction');
  }
  if (!sabotage) return;
  const server = realpathSync(`${parts}/server`);
  mkdirSync(`${target}/server`);
  for (const part of ['app', 'chunks', 'node_modules']) symlinkSync(`${server}/${part}`, `${target}/server/${part}`, 'junction');
  cpSync(`${server}/windows`, `${target}/server/windows`, { recursive: true });
  copyFileSync(`${server}/bootstrap.sql`, `${target}/server/bootstrap.sql`);
  writeFileSync(`${target}/server/windows/launch.mjs`, sabotage);
}
// Les modules du serveur sont regroupés : une version sabotée parle à la base avec l'outil livré.
const connection = `import { execFileSync } from 'node:child_process';
const { env } = process;
const sql = (text) => execFileSync('../postgres/bin/psql.exe', ['-X', '-q', '-v', 'ON_ERROR_STOP=1', '-c', text], {
  windowsHide: true,
  env: { ...env, PGHOST: '127.0.0.1', PGPORT: env.DB_PORT, PGUSER: env.DB_USERNAME, PGPASSWORD: env.DB_PASSWORD, PGDATABASE: env.DB_DATABASE_NAME },
});`;
const destroys = `${connection}
sql('drop table asset cascade');
console.log('migration ratée exprès');
process.exit(1);`;
// L'interface annonce qu'elle est prête, puis les traitements tombent.
const halfWorks = `${connection}
import { createServer } from 'node:http';
if (process.argv[2] === 'api') {
  sql('create table reste_de_la_nouvelle_version (id int)');
  createServer((_, response) => response.end('{}')).listen(+env.IMMICH_PORT, '127.0.0.1', () => console.log('@vitrine {"event":"ready"}'));
  process.stdin.on('end', () => process.exit(0)).resume();
} else {
  console.log('traitements en panne exprès');
  process.exit(3);
}`;
const neverReady = `${connection}
sql('drop table album cascade');
console.log('attente sans fin');
setInterval(() => {}, 1000);`;

makeVersion('4.0.1-1');
writeFileSync(`${root}/install.json`, JSON.stringify({ current: '4.0.1-1' }));
const install = () => JSON.parse(readFileSync(`${root}/install.json`, 'utf8'));
const versions = () => readdirSync(`${root}/versions`).sort().join(', ');

const hote = await Hote.create(root, `${folder}/données é`);
await hote.launch();
await hote.start();
await hote.admin();
await hote.api('POST', '/albums', { albumName: 'Précieux' });
const intact = async () => (await hote.api('GET', '/albums')).map((album) => album.albumName).join() === 'Précieux';
const update = (version) => hote.outcome({ cmd: 'update', version });
const leftovers = () => readdirSync(hote.data).filter((name) => name.startsWith('db.'));

let services = hote.services();
let result = await update('4.0.1.9');
check('version absente refusée sans rien arrêter', !result.good && hote.services() === services && (await intact()), `${result.text} (${services})`);

makeVersion('4.0.1.2', destroys);
result = await update('4.0.1.2');
check('version qui détruit la base : retour automatique', !result.good && install().current === '4.0.1-1' && (await intact()), `${result.text} (${result.seconds})`);

makeVersion('4.0.1.3', halfWorks);
result = await update('4.0.1.3');
check('traitements en panne : retour automatique', !result.good && install().current === '4.0.1-1' && (await intact()), `${result.text} (${result.seconds})`);

// Coupure de courant pendant l'essai, base déjà modifiée.
async function cutDuringTrial() {
  if (!existsSync(`${root}/versions/4.0.1.4`)) makeVersion('4.0.1.4', neverReady);
  const before = hote.log('api').length;
  await hote.ask({ cmd: 'update', version: '4.0.1.4' });
  const changed = await until(() => hote.log('api').slice(before).includes('attente sans fin'), 90, 50);
  kill(hote.host.pid);
  await hote.exited;
  check('coupure pendant l\'essai', changed && install().trial === true && install().current === '4.0.1.4', JSON.stringify(install()));
}
await cutDuringTrial();
await hote.launch();
await hote.start();
check('version précédente et base revenues au lancement', install().current === '4.0.1-1' && (await intact()), (await hote.status()).notice.text);
check('aucun reste de l\'essai', leftovers().length === 0, readdirSync(hote.data).join(', '));

// Version saine, posée par un installateur pendant que l'hôte est fermé, alors que l'essai d'une autre n'est pas fini.
await cutDuringTrial();
makeVersion('4.0.1.5');
writeFileSync(`${root}/install.json`, JSON.stringify({ ...install(), pending: '4.0.1.5' }));
const start = performance.now();
await hote.launch();
// Une photo envoyée pendant l'essai disparaîtrait avec un retour en arrière : la porte habituelle doit rester fermée.
const onTrial = () => {
  try {
    return install().trial === true;
  } catch {
    return false; // fichier en cours de remplacement
  }
};
const seen = { tries: 0, open: 0 };
await until(async () => {
  const before = onTrial();
  const open = await fetch(`http://127.0.0.1:${hote.port}/api/server/ping`).then(() => true, () => false);
  if (before && onTrial()) (seen.tries++, (seen.open += open));
  const { notice, phase } = await hote.status();
  return notice?.good && phase === 'running';
}, 180, 100);
const status = await hote.status();
check('version saine adoptée au lancement', status.version === '4.0.1.5' && status.phase === 'running' && (await intact()), `${status.notice?.text} (${since(start)})`);
check('personne n’entre pendant l’essai', seen.tries > 5 && seen.open === 0, `${seen.tries} essais, ${seen.open} entrée(s)`);
check('une seule version précédente gardée', versions() === '4.0.1-1, 4.0.1.5' && install().previous === '4.0.1-1' && !install().trial, versions());
check('composants partagés intacts après le ménage', existsSync(`${parts}/node/node.exe`) && existsSync(`${parts}/server/app/dist`));
check('aucun reste de la mise à jour', leftovers().length === 0);

// Retour demandé : un essai comme un autre, qui garde ce qui est arrivé depuis.
await hote.album('Récent');
result = await update('4.0.1-1');
const { current: now, previous } = install();
const kept = (await hote.albums()) === 'Précieux, Récent';
check('retour demandé à la version précédente, sans rien perdre', result.good && now === '4.0.1-1' && previous === '4.0.1.5' && kept, `${result.text} (${result.seconds})`);

// Base d'une autre version majeure de PostgreSQL : refus avant tout changement.
makeVersion('4.0.1.6');
services = hote.services();
writeFileSync(`${hote.data}/db/PG_VERSION`, '18\n');
result = await update('4.0.1.6');
writeFileSync(`${hote.data}/db/PG_VERSION`, '19\n');
const untouched = install().current === '4.0.1-1' && hote.services() === services;
check('autre version majeure de PostgreSQL refusée sans rien arrêter', !result.good && result.text.includes('PostgreSQL') && untouched, result.text);

const safety = (await hote.ask({ cmd: 'backups' })).items.filter((backup) => backup.reason === 'safety');
check('sauvegardes de sécurité, trois au plus', safety.length === 3, safety.map((backup) => backup.name).join(', '));
await hote.quit();
finish();
