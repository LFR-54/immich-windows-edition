// Passage from a version of the time when the project was called "Vitrine" (up to 4.0.1.6): the host of that time fills a data
// folder, then the present one takes it over, tries its version, fails, goes back, and succeeds.
// Usage: node former.mjs <program> <new test folder> <test-assets corpus> [program of that time, with its version "dev"]
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { Bench, PROGRAM, check, finish, freePort, need, since, until } from './bench.mjs';

const [source, folder, corpus, former = 'C:/iwe/build/stage-i'] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
const root = `${folder}/programme`;
const data = `${folder}/données é`;
mkdirSync(`${root}/versions`, { recursive: true });
mkdirSync(`${data}/config`, { recursive: true });

/** Version made of links to another program; `launcher` replaces that of the server. */
function makeVersion(from, name, launcher) {
  const { current } = JSON.parse(readFileSync(`${from}/install.json`, 'utf8'));
  const [parts, target] = [`${from}/versions/${current}`, `${root}/versions/${name}`];
  mkdirSync(target);
  for (const part of readdirSync(parts)) {
    if (part !== 'server' || !launcher) symlinkSync(realpathSync(`${parts}/${part}`), `${target}/${part}`, 'junction');
  }
  if (!launcher) return;
  const server = realpathSync(`${parts}/server`);
  mkdirSync(`${target}/server`);
  for (const part of ['app', 'chunks', 'node_modules']) symlinkSync(`${server}/${part}`, `${target}/server/${part}`, 'junction');
  cpSync(`${server}/windows`, `${target}/server/windows`, { recursive: true });
  copyFileSync(`${server}/bootstrap.sql`, `${target}/server/bootstrap.sql`);
  writeFileSync(`${target}/server/windows/launch.mjs`, launcher);
}

const install = () => JSON.parse(readFileSync(`${root}/install.json`, 'utf8'));
copyFileSync(`${former}/${PROGRAM}`, `${root}/${PROGRAM}`);
makeVersion(former, '4.0.1.6');
writeFileSync(`${root}/install.json`, JSON.stringify({ current: '4.0.1.6' }));
const [web, postgres, valkey, ml] = await Promise.all([freePort(), freePort(), freePort(), freePort()]);
writeFileSync(`${data}/config/vitrine.json`, JSON.stringify({
  language: 'fr', web: { port: web }, ports: { postgres, valkey, ml }, startup: { startServer: false }, update: { check: false }, limits: { cpuPercent: 37 },
}));

const old = new Bench(root, data, 'vitrine');
old.port = web;
await old.launch();
await old.start();
await old.admin();
const id = await old.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);
need('preview made by the former version', await until(() => old.thumbnail(id), 240, 500));
await old.album('Of that time');
const backup = await old.backUp();
need('backup made by the former version', backup.name && existsSync(`${data}/backups/${backup.name}`), backup.name);
await old.idle();
await old.quit();
need('data folder of that time', existsSync(`${data}/config/vitrine.json`) && existsSync(`${data}/db/vitrine.prepared`));

// The installer replaces the program and announces the version to try.
copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
makeVersion(source, '4.0.1.1', "console.log('not today'); process.exit(4);\n");
writeFileSync(`${root}/install.json`, JSON.stringify({ current: '4.0.1.6', pending: '4.0.1.1' }));
const bench = new Bench(root, data);
Object.assign(bench, { port: web, token: old.token, account: old.account });
let start = performance.now();
await bench.launch();
await until(async () => ['running', 'failed'].includes((await bench.status()).phase), 180, 200);
let status = await bench.status();
const intact = async () => (await bench.albums()) === 'Of that time' && Boolean(await bench.thumbnail(id));
check('new version failing: the former server is back, run by the new host', status.phase === 'running' && install().current === '4.0.1.6' && (await intact()), `${status.notice?.text} (${since(start)})`);
check('its background work too', await until(async () => (await bench.status()).components.some(({ name, running }) => name === 'microservices' && running), 60));
const again = await bench.upload(`${corpus}/albums/nature/prairie_falcon.jpg`);
check('it still works: another photo', await until(() => bench.thumbnail(again), 120, 500));
check('settings kept under their new name', existsSync(`${data}/config/settings.json`) && !existsSync(`${data}/config/vitrine.json`) && (await bench.ask({ cmd: 'settings' })).limits.cpuPercent === 37);

makeVersion(source, '4.0.1.2');
start = performance.now();
const result = await bench.outcome({ cmd: 'update', version: '4.0.1.2' });
check('healthy version: adopted', result.good && install().current === '4.0.1.2' && (await intact()), `${result.text} (${result.seconds})`);
await bench.start();
await bench.idle();
const names = readdirSync(data, { recursive: true }).filter((name) => /vitrine/i.test(name) && !/^(media|backups)/.test(name));
check('no file carries the old name any more', names.every((name) => /logs/.test(name)), names.join(', '));
const role = readFileSync(`${data}/logs/app.log`, 'utf8');
check('no error in the log of the host', !/erreur|impossible/i.test(role.split('4.0.1.2').at(-1)), role.split('\n').filter((line) => /erreur|impossible/i.test(line)).slice(-3).join(' | '));
const restored = await bench.outcome({ cmd: 'restore', name: backup.name, settings: true });
check('a backup of that time can be restored', restored.good && (await intact()), `${restored.text} (${restored.seconds})`);

// Back to the former version on demand: it finds its database.
const back = await bench.outcome({ cmd: 'update', version: '4.0.1.6' });
check('return to the former version on demand', back.good && install().current === '4.0.1.6' && (await intact()), `${back.text} (${back.seconds})`);
await bench.stop();
await bench.quit();
finish();
