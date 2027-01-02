// Starts, stops, competing instances, busy port, forgotten password, lost secrets and confidentiality.
// Usage: node stop.mjs <program> <new data folder>
import { once } from 'node:events';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { spawnSync } from 'node:child_process';
import { Bench, PROGRAM, check, finish, since, sleep, until } from './bench.mjs';

const [root, data] = process.argv.slice(2);
const bench = await Bench.create(root, data);
await bench.launch();

const blocker = createServer().listen(bench.port, '127.0.0.1');
await bench.ask({ cmd: 'start' });
const refused = await bench.phase('failed', 20);
check('busy port: clear message, nothing started', refused.message.includes(String(bench.port)) && bench.tree().length === 0, refused.message);
await new Promise((done) => blocker.close(done));

const plain = (seen) => seen.at(-1).steps.map(({ name, state }) => `${name}=${state}`).join(' ');
const failedSteps = refused.steps.map(({ name, state }) => `${name}=${state}`).join(' ');
check('the step that failed is shown', /^checks=failed database=waiting/.test(failedSteps), failedSteps);
let start = performance.now();
await bench.ask({ cmd: 'start' });
const starting = await bench.steps('running');
console.log(`       first start: ${since(start)}: ${starting.at(-1).steps.map(({ label, seconds }) => `${label} ${seconds.toFixed(1)} s`).join(', ')}`);
const ordered = starting.every(({ steps }) => !/waiting.*(running|done)|running.*running/.test(steps.map(({ state }) => state).join(' ')));
check('steps of the start, one after the other', ordered && starting.length >= 5 && !/waiting|running|failed/.test(plain(starting)), `${starting.length} states seen`);
await bench.start();
await until(() => /Geodata import completed/.test(bench.log('microservices')), 90);

const second = spawnSync(`${bench.root}/${PROGRAM}`, ['serve', '--data', bench.data], { encoding: 'utf8', timeout: 10_000, windowsHide: true });
check('second instance refused on the same data', second.status === 1, `code ${second.status}`);

// Forgotten administrator password. The host returns the address of the account, or the reason for a refusal.
const forget = (password, disconnect) => bench.ask({ cmd: 'password', password, disconnect }).catch(({ message }) => message);
const opens = (password) => bench.api('POST', '/auth/login', { ...bench.account, password }).then(() => true, () => false);
const connected = () => bench.api('GET', '/users/me').then(() => true, () => false);
const chosen = `Chosen-${crypto.randomUUID()}`;
const orphan = await forget(chosen);
check('forgotten password: refused without an administrator', orphan.includes('Aucun compte administrateur'), orphan);
await bench.admin();
const { email, password: old } = bench.account;
const short = await forget('seven..');
check('password too short: refused, the old one stays', short.includes('8 caractères') && (await opens(old)), short);
const changed = await forget(chosen);
check('forgotten password: the new one opens, the old one no longer does', changed === email && (await opens(chosen)) && !(await opens(old)), changed);
check('devices already signed in stay so', await connected());
await forget(chosen, true);
check('they are signed out on demand', !(await connected()) && (await opens(chosen)));

const tree = bench.tree();
const file = `${bench.data}/config/secrets.json`;
const secrets = JSON.parse(readFileSync(file, 'utf8'));
const encrypted = (values) => Object.values(values).every((value) => /^01000000d08c9ddf0115d1118c7a00c04fc297eb/.test(value));
check('secrets encrypted on the drive', encrypted(secrets), `${Object.keys(secrets).length} DPAPI secrets`);
const password = readFileSync(`${bench.data}/queue/valkey.conf`, 'utf8').match(/^requirepass (\w+)$/m)[1];
check('no password on the command lines', tree.length > 5 && !tree.some(({ command }) => command.includes(password) || /password/i.test(command)), `${tree.length} processes`);
const logs = readdirSync(`${bench.data}/logs`).map((name) => readFileSync(`${bench.data}/logs/${name}`, 'utf8'));
check('no password in the logs', !logs.some((text) => [password, chosen, old].some((secret) => text.includes(secret))));
const listening = spawnSync('netstat.exe', ['-ano', '-p', 'TCP'], { encoding: 'utf8' }).stdout.split('\n').filter((line) => /LISTENING/.test(line));
const mine = new Set(tree.map((item) => String(item.id)));
const open = listening.map((line) => line.trim().split(/\s+/)).filter((parts) => mine.has(parts.at(-1)));
check('every port limited to this computer', open.length > 0 && open.every((parts) => parts[1].startsWith('127.0.0.1:')), open.map((parts) => parts[1]).join(', '));

// A browser opens connections ahead of time, without asking anything: they must not hold back the stop.
const silent = connect(bench.port, '127.0.0.1').on('error', () => {});
await once(silent, 'connect');
start = performance.now();
await bench.ask({ cmd: 'stop' });
const stopping = await bench.steps('stopped');
const time = since(start);
const closed = stopping.at(-1).steps.map(({ label, seconds }) => `${label} ${seconds.toFixed(1)} s`).join(', ');
check('steps of the stop', stopping.some(({ text }) => text.startsWith('jobs=running')) && plain(stopping) === 'jobs=done close-web=done close-queue=done close-database=done', closed);
await sleep(500);
check('complete stop, despite a silent connection', bench.tree().length === 0, time);
silent.destroy();
const postgres = bench.log('postgres');
check('database closed cleanly', /database system is shut down\s*$/.test(postgres));
check('no connection cut short', !/10054|unexpected EOF|terminating connection/.test(postgres), postgres.split('\n').filter((line) => /10054|unexpected EOF|terminating/.test(line)).slice(0, 2).join(' | '));

// Windows loses the key of the secrets when an administrator resets the password of the session. A damaged ending has
// the same effect: they can no longer be decrypted.
const lost = Object.fromEntries(Object.entries(secrets).map(([name, value]) => [name, `${value.slice(0, -8)}deadbeef`]));
writeFileSync(file, JSON.stringify(lost));
for (let turn = 1; turn <= 3; turn++) {
  start = performance.now();
  await bench.start();
  const up = since(start);
  if (turn === 1) {
    const renewed = JSON.parse(readFileSync(file, 'utf8'));
    const replaced = Object.keys(secrets).every((name) => renewed[name] !== secrets[name] && renewed[name] !== lost[name]);
    check('secrets no longer readable: replaced, database and account intact', replaced && encrypted(renewed) && (await opens(chosen)), up);
    check('no new secret in the log', !/ALTER ROLE|PASSWORD '/.test(bench.log('app') + bench.log('postgres')));
  }
  start = performance.now();
  await bench.stop();
  check(`cycle ${turn}`, bench.tree().length === 0, `start ${up}, stop ${since(start)}`);
}
start = performance.now();
await bench.ask({ cmd: 'start' });
await sleep(1500);
await bench.stop();
check('stop asked for during a start', bench.tree().length === 0, since(start));
const forced = bench.log('app').split('\n').filter((line) => line.includes('arrêt forcé'));
check('five stops, none forced', forced.length === 0, forced.join(' | '));
const code = await bench.quit();
check('host closed', code === 0, `code ${code}`);
finish();