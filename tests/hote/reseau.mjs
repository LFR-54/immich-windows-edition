// Ouverture au réseau local : jamais sans administrateur, même après une restauration. Et port de l'IA occupé.
// Usage : node reseau.mjs <programme> <dossier d'essai neuf> <corpus test-assets>
// Le lanceur d'essai note l'adresse d'écoute demandée par l'hôte puis reste sur 127.0.0.1 : écouter vraiment sur le
// réseau ferait apparaître une alerte du pare-feu sur le bureau.
import { once } from 'node:events';
import { existsSync, readFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { Hote, check, finish, freePort, since, sleep, until, withLauncher } from './banc.mjs';

const [source, folder, corpus] = process.argv.slice(2);
if (existsSync(folder)) throw new Error(`${folder} existe déjà`);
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
const hote = await Hote.create(root, `${folder}/données`, { ml: { enabled: true } });
const starts = () => readFileSync(`${hote.data}/tmp/adresses.txt`, 'utf8').trim().split('\n').filter((line) => line.startsWith('api'));
const last = () => starts().at(-1).split(' ')[1];
let visits = 0;
const { ports } = JSON.parse(readFileSync(`${hote.data}/config/vitrine.json`, 'utf8'));
const stranger = createServer((socket) => (visits++, socket.destroy())).listen(ports.ml, '127.0.0.1');
await hote.launch();
await hote.save({ web: { lan: true } });
await hote.start();
const problem = (await hote.status()).mlProblem ?? '';
check('port de l’IA pris par un autre programme : signalé, IA coupée', problem.includes('IA indisponible') && starts().every((line) => line.endsWith(' 0')), problem);
check('réseau local demandé, mais fermé sans administrateur', last() === '127.0.0.1' && (await hote.status()).setupNeeded, starts().join(', '));
const empty = await hote.backUp();

let start = performance.now();
await hote.admin();
// Aucune règle n'existe pour cette installation d'essai, et la créer demanderait des droits d'administrateur.
const blocked = await until(async () => (await hote.status()).lanBlocked, 40);
await until(async () => (await hote.status()).phase === 'running', 40);
const quiet = starts().length;
await sleep(6000);
check('administrateur créé, pare-feu sans règle : toujours fermé, et signalé', blocked && last() === '127.0.0.1' && (await hote.status()).addresses.length === 0, starts().join(', '));
check('elle attend sans relancer l’interface en boucle', starts().length === quiet, `${quiet} lancement(s)`);
start = performance.now();
await hote.save({ web: { checkFirewall: false } });
check('ouverture sans rien redémarrer d’autre', await until(async () => last() === '0.0.0.0' && (await hote.status()).phase === 'running', 40) && !(await hote.status()).restartNeeded, since(start));
check('adresses du réseau annoncées', (await hote.status()).addresses.length > 0 && !(await hote.status()).setupNeeded, (await hote.status()).addresses.length);
// Une adresse qui n'est ni celle de cette machine ni celle d'un réseau privé joue l'inconnu venu d'Internet.
const visit = (localAddress) =>
  new Promise((done) => {
    let answer = '';
    const socket = connect({ port: hote.port, host: '127.0.0.1', localAddress });
    socket.on('connect', () => socket.write('GET /api/server/ping HTTP/1.1\r\nHost: vitrine\r\nConnection: close\r\n\r\n'));
    socket.on('data', (data) => (answer += data)).on('error', () => {}).on('close', () => done(answer));
  });
const [friend, outsider] = [await visit('127.0.0.1'), await visit('127.0.0.2')];
check('visiteur d’ailleurs coupé par le serveur lui-même', friend.includes('pong') && outsider === '', outsider.split('\r\n')[0]);
const opened = starts().length;
const id = await hote.upload(`${corpus}/formats/jpg/el_torcal_rocks.jpg`);
await until(() => hote.thumbnail(id), 60);
check('aucune donnée envoyée à l’occupant du port', visits === 0, `${visits} connexion(s)`);
await hote.stop();
await hote.start();
check('ouverture directe aux démarrages suivants', starts().length === opened + 1 && last() === '0.0.0.0', starts().join(', '));

// Changement de port en marche : la nouvelle adresse répond, l'ancienne non, et la base n'a pas bougé.
const base = () => hote.tree().find((item) => item.name === 'postgres.exe' && item.parent === hote.host.pid)?.id;
const answers = (port) => fetch(`http://127.0.0.1:${port}/api/server/ping`).then((response) => response.ok, () => false);
const [engine, old] = [base(), hote.port];
const refusal = await hote.save({ web: { port: ports.ml } }).then(() => '', ({ message }) => message);
check('port déjà choisi pour l’IA : refusé', refusal.includes('même port'), refusal);
const busy = createServer().listen(0, '127.0.0.1');
await once(busy, 'listening');
const taken = await hote.save({ web: { port: busy.address().port } }).then(() => '', ({ message }) => message);
check('port pris par un autre programme : refusé, l’adresse ne change pas', taken.includes('déjà pris') && (await answers(old)), taken);
busy.close();
hote.port = await freePort();
start = performance.now();
await hote.save({ web: { port: hote.port } });
const moved = await until(async () => (await answers(hote.port)) && (await hote.status()).url.endsWith(`:${hote.port}`), 40);
check('port changé sans redémarrer la base', moved && !(await answers(old)) && base() === engine, since(start));

const result = await hote.outcome({ cmd: 'restore', name: empty.name });
const closed = await until(async () => (await hote.status()).setupNeeded, 20);
check('base sans administrateur restaurée : le réseau se referme', result.good && closed && last() === '127.0.0.1', starts().join(', '));
stranger.close();
await hote.quit();
finish();
