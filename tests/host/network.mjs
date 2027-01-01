// Opening to the local network: never without an administrator, even after a restore. And AI port already in use.
// Usage: node network.mjs <program> <new test folder> <test-assets corpus>
// The test launcher notes the listening address asked for by the host, then stays on 127.0.0.1: really listening on the
// network would bring up a firewall alert on the desktop.
import { once } from 'node:events';
import { existsSync, readFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { Bench, check, finish, freePort, since, sleep, until, withLauncher } from './bench.mjs';

const [source, folder, corpus] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} already exists`);
const root = `${folder}/programme`;
withLauncher(
  source,
  root,
  (real) => `import { appendFileSync } from 'node:fs';
const { env, argv } = process;
appendFileSync(env.TEMP + '/adresses.txt', [argv[2], env.IMMICH_HOST, env.VITRINE_ML].join(' ') + '\\n');
env.IMMICH_HOST = '127.0.0.1';
await import(${real('windows/launch.mjs')});
`,
);
const bench = await Bench.create(root, `${folder}/données`, { ml: { enabled: true } });
const starts = () => readFileSync(`${bench.data}/tmp/adresses.txt`, 'utf8').trim().split('\n').filter((line) => line.startsWith('api'));
const last = () => starts().at(-1).split(' ')[1];
let visits = 0;
const { ports } = JSON.parse(readFileSync(`${bench.data}/config/vitrine.json`, 'utf8'));
const stranger = createServer((socket) => (visits++, socket.destroy())).listen(ports.ml, '127.0.0.1');
await bench.launch();
await bench.save({ web: { lan: true } });
await bench.start();
const problem = (await bench.status()).mlProblem ?? '';
check('AI port taken by another program: reported, AI off', problem.includes('IA indisponible') && starts().every((line) => line.endsWith(' 0')), problem);
check('local network asked for, but closed without an administrator', last() === '127.0.0.1' && (await bench.status()).setupNeeded, starts().join(', '));
const empty = await bench.backUp();

let start = performance.now();
await bench.admin();
// No rule exists for this test installation, and creating one would ask for administrator rights.
const blocked = await until(async () => (await bench.status()).lanBlocked, 40);
await until(async () => (await bench.status()).phase === 'running', 40);
const quiet = starts().length;
await sleep(6000);
check('administrator created, firewall without a rule: still closed, and reported', blocked && last() === '127.0.0.1' && (await bench.status()).addresses.length === 0, starts().join(', '));
check('it waits without restarting the web interface in a loop', starts().length === quiet, `${quiet} start(s)`);
start = performance.now();
await bench.save({ web: { checkFirewall: false } });
check('opening without restarting anything else', await until(async () => last() === '0.0.0.0' && (await bench.status()).phase === 'running', 40) && !(await bench.status()).restartNeeded, since(start));
check('network addresses announced', (await bench.status()).addresses.length > 0 && !(await bench.status()).setupNeeded, (await bench.status()).addresses.length);
// An address that is neither this computer's nor a private network's plays the stranger from the Internet.
const visit = (localAddress) =>
  new Promise((done) => {
    let answer = '';
    const socket = connect({ port: bench.port, host: '127.0.0.1', localAddress });
    socket.on('connect', () => socket.write('GET /api/server/ping HTTP/1.1\r\nHost: vitrine\r\nConnection: close\r\n\r\n'));
    socket.on('data', (data) => (answer += data)).on('error', () => {}).on('close', () => done(answer));
  });
const [friend, outsider] = [await visit('127.0.0.1'), await visit('127.0.0.2')];
check('visitor from elsewhere cut off by the server itself', friend.includes('pong') && outsider === '', outsider.split('\r\n')[0]);
const opened = starts().length;
const id = await bench.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);
await until(() => bench.thumbnail(id), 60);
check('no data sent to whoever holds the port', visits === 0, `${visits} connection(s)`);
await bench.stop();
await bench.start();
check('direct opening at the next starts', starts().length === opened + 1 && last() === '0.0.0.0', starts().join(', '));

// Port changed while running: the new address answers, the old one does not, and the database has not moved.
const base = () => bench.tree().find((item) => item.name === 'postgres.exe' && item.parent === bench.host.pid)?.id;
const answers = (port) => fetch(`http://127.0.0.1:${port}/api/server/ping`).then((response) => response.ok, () => false);
const [engine, old] = [base(), bench.port];
const refusal = await bench.save({ web: { port: ports.ml } }).then(() => '', ({ message }) => message);
check('port already chosen for the AI: refused', refusal.includes('même port'), refusal);
const busy = createServer().listen(0, '127.0.0.1');
await once(busy, 'listening');
const taken = await bench.save({ web: { port: busy.address().port } }).then(() => '', ({ message }) => message);
check('port taken by another program: refused, the address does not change', taken.includes('déjà pris') && (await answers(old)), taken);
busy.close();
bench.port = await freePort();
start = performance.now();
await bench.save({ web: { port: bench.port } });
const moved = await until(async () => (await answers(bench.port)) && (await bench.status()).url.endsWith(`:${bench.port}`), 40);
check('port changed without restarting the database', moved && !(await answers(old)) && base() === engine, since(start));

const result = await bench.outcome({ cmd: 'restore', name: empty.name });
const closed = await until(async () => (await bench.status()).setupNeeded, 20);
check('database without an administrator restored: the network closes again', result.good && closed && last() === '127.0.0.1', starts().join(', '));
stranger.close();
await bench.quit();
finish();
