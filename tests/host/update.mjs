// Real updates: healthy version, return to the previous one, version that destroys the database, background work failing,
// cut during the trial.
// Usage: node update.mjs <program> <new test folder>
// The test versions share the components of the program through links; only the launcher changes.
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Bench, PROGRAM, check, finish, kill, since, until } from './bench.mjs';

const [source, folder] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
const root = `${folder}/programme`;
const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
const parts = `${source}/versions/${current}`;
mkdirSync(`${root}/versions`, { recursive: true });
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);

/** Version made of links, with a modified launcher if `sabotage` is given. */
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
// The server modules are bundled: a sabotaged version talks to the database with the tool shipped.
const connection = `import { execFileSync } from 'node:child_process';
const { env } = process;
const sql = (text) => execFileSync('../postgres/bin/psql.exe', ['-X', '-q', '-v', 'ON_ERROR_STOP=1', '-c', text], {
  windowsHide: true,
  env: { ...env, PGHOST: '127.0.0.1', PGPORT: env.DB_PORT, PGUSER: env.DB_USERNAME, PGPASSWORD: env.DB_PASSWORD, PGDATABASE: env.DB_DATABASE_NAME },
});`;
const destroys = `${connection}
sql('drop table asset cascade');
console.log('migration failed on purpose');
process.exit(1);`;
// The web interface says that it is ready, then the background work fails.
const halfWorks = `${connection}
import { createServer } from 'node:http';
if (process.argv[2] === 'api') {
  sql('create table reste_de_la_nouvelle_version (id int)');
  createServer((_, response) => response.end('{}')).listen(+env.IMMICH_PORT, '127.0.0.1', () => console.log('@vitrine {"event":"ready"}'));
  process.stdin.on('end', () => process.exit(0)).resume();
} else {
  console.log('background work failing on purpose');
  process.exit(3);
}`;
const neverReady = `${connection}
sql('drop table album cascade');
console.log('endless wait');
setInterval(() => {}, 1000);`;

makeVersion('4.0.1-1');
writeFileSync(`${root}/install.json`, JSON.stringify({ current: '4.0.1-1' }));
const install = () => JSON.parse(readFileSync(`${root}/install.json`, 'utf8'));
const versions = () => readdirSync(`${root}/versions`).sort().join(', ');

const bench = await Bench.create(root, `${folder}/données é`);
await bench.launch();
await bench.start();
await bench.admin();
await bench.api('POST', '/albums', { albumName: 'Precious' });
const intact = async () => (await bench.api('GET', '/albums')).map((album) => album.albumName).join() === 'Precious';
const update = (version) => bench.outcome({ cmd: 'update', version });
const leftovers = () => readdirSync(bench.data).filter((name) => name.startsWith('db.'));

let services = bench.services();
let result = await update('4.0.1.9');
check('missing version refused without stopping anything', !result.good && bench.services() === services && (await intact()), `${result.text} (${services})`);

makeVersion('4.0.1.2', destroys);
result = await update('4.0.1.2');
check('version that destroys the database: automatic return', !result.good && install().current === '4.0.1-1' && (await intact()), `${result.text} (${result.seconds})`);

makeVersion('4.0.1.3', halfWorks);
result = await update('4.0.1.3');
check('traitements en panne : retour automatique', !result.good && install().current === '4.0.1-1' && (await intact()), `${result.text} (${result.seconds})`);

// Power cut during the trial, database already modified.
async function cutDuringTrial() {
  if (!existsSync(`${root}/versions/4.0.1.4`)) makeVersion('4.0.1.4', neverReady);
  const before = bench.log('api').length;
  await bench.ask({ cmd: 'update', version: '4.0.1.4' });
  const changed = await until(() => bench.log('api').slice(before).includes('endless wait'), 90, 50);
  kill(bench.host.pid);
  await bench.exited;
  check('cut during the trial', changed && install().trial === true && install().current === '4.0.1.4', JSON.stringify(install()));
}
await cutDuringTrial();
await bench.launch();
await bench.start();
check('previous version and database back at startup', install().current === '4.0.1-1' && (await intact()), (await bench.status()).notice.text);
check('nothing left of the trial', leftovers().length === 0, readdirSync(bench.data).join(', '));

// Healthy version, placed by an installer while the host is closed, when the trial of another one is not over.
await cutDuringTrial();
makeVersion('4.0.1.5');
writeFileSync(`${root}/install.json`, JSON.stringify({ ...install(), pending: '4.0.1.5' }));
const start = performance.now();
await bench.launch();
// A photo sent during the trial would disappear if it went back: the usual door must stay closed.
const onTrial = () => {
  try {
    return install().trial === true;
  } catch {
    return false; // file being replaced
  }
};
const seen = { tries: 0, open: 0 };
await until(async () => {
  const before = onTrial();
  const open = await fetch(`http://127.0.0.1:${bench.port}/api/server/ping`).then(() => true, () => false);
  if (before && onTrial()) (seen.tries++, (seen.open += open));
  const { notice, phase } = await bench.status();
  return notice?.good && phase === 'running';
}, 180, 100);
const status = await bench.status();
check('healthy version adopted at startup', status.version === '4.0.1.5' && status.phase === 'running' && (await intact()), `${status.notice?.text} (${since(start)})`);
check('nobody gets in during the trial', seen.tries > 5 && seen.open === 0, `${seen.tries} tries, ${seen.open} got in`);
check('a single previous version kept', versions() === '4.0.1-1, 4.0.1.5' && install().previous === '4.0.1-1' && !install().trial, versions());
check('shared components intact after the cleanup', existsSync(`${parts}/node/node.exe`) && existsSync(`${parts}/server/app/dist`));
check('nothing left of the update', leftovers().length === 0);

// Return on demand: a trial like any other, which keeps what has come in since.
await bench.album('Recent');
result = await update('4.0.1-1');
const { current: now, previous } = install();
const kept = (await bench.albums()) === 'Precious, Recent';
check('return to the previous version on demand, without losing anything', result.good && now === '4.0.1-1' && previous === '4.0.1.5' && kept, `${result.text} (${result.seconds})`);

// Database of another major version of PostgreSQL: refused before any change.
makeVersion('4.0.1.6');
services = bench.services();
writeFileSync(`${bench.data}/db/PG_VERSION`, '18\n');
result = await update('4.0.1.6');
writeFileSync(`${bench.data}/db/PG_VERSION`, '19\n');
const untouched = install().current === '4.0.1-1' && bench.services() === services;
check('other major version of PostgreSQL refused without stopping anything', !result.good && result.text.includes('PostgreSQL') && untouched, result.text);

const safety = (await bench.ask({ cmd: 'backups' })).items.filter((backup) => backup.reason === 'safety');
check('safety backups, three at most', safety.length === 3, safety.map((backup) => backup.name).join(', '));
await bench.quit();
finish();
