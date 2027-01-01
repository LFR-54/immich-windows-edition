// Démarrages, arrêts, instances concurrentes, port occupé, mot de passe oublié, secrets perdus et confidentialité.
// Usage : node arret.mjs <programme> <dossier de données neuf>
import { once } from 'node:events';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { spawnSync } from 'node:child_process';
import { Hote, PROGRAM, check, finish, since, sleep, until } from './banc.mjs';

const [root, data] = process.argv.slice(2);
const hote = await Hote.create(root, data);
await hote.launch();

const blocker = createServer().listen(hote.port, '127.0.0.1');
await hote.ask({ cmd: 'start' });
const refused = await hote.phase('failed', 20);
check('port occupé : message clair, rien de lancé', refused.message.includes(String(hote.port)) && hote.tree().length === 0, refused.message);
await new Promise((done) => blocker.close(done));

let start = performance.now();
await hote.start();
console.log(`       premier démarrage : ${since(start)}`);
await until(() => /Geodata import completed/.test(hote.log('microservices')), 90);

const second = spawnSync(`${hote.root}/${PROGRAM}`, ['serve', '--data', hote.data], { encoding: 'utf8', timeout: 10_000, windowsHide: true });
check('seconde instance refusée sur les mêmes données', second.status === 1, `code ${second.status}`);

// Mot de passe de l'administrateur oublié. L'hôte rend l'adresse du compte, ou la raison d'un refus.
const forget = (password, disconnect) => hote.ask({ cmd: 'password', password, disconnect }).catch(({ message }) => message);
const opens = (password) => hote.api('POST', '/auth/login', { ...hote.account, password }).then(() => true, () => false);
const connected = () => hote.api('GET', '/users/me').then(() => true, () => false);
const chosen = `Choisi-${crypto.randomUUID()}`;
const orphan = await forget(chosen);
check('mot de passe oublié : refusé sans administrateur', orphan.includes('Aucun compte administrateur'), orphan);
await hote.admin();
const { email, password: old } = hote.account;
const short = await forget('sept...');
check('mot de passe trop court : refusé, l’ancien reste', short.includes('8 caractères') && (await opens(old)), short);
const changed = await forget(chosen);
check('mot de passe oublié : le nouveau ouvre, l’ancien plus', changed === email && (await opens(chosen)) && !(await opens(old)), changed);
check('les appareils déjà connectés le restent', await connected());
await forget(chosen, true);
check('ils sont déconnectés à la demande', !(await connected()) && (await opens(chosen)));

const tree = hote.tree();
const file = `${hote.data}/config/secrets.json`;
const secrets = JSON.parse(readFileSync(file, 'utf8'));
const encrypted = (values) => Object.values(values).every((value) => /^01000000d08c9ddf0115d1118c7a00c04fc297eb/.test(value));
check('secrets chiffrés sur le disque', encrypted(secrets), `${Object.keys(secrets).length} secrets DPAPI`);
const password = readFileSync(`${hote.data}/queue/valkey.conf`, 'utf8').match(/^requirepass (\w+)$/m)[1];
check('aucun mot de passe dans les lignes de commande', tree.length > 5 && !tree.some(({ command }) => command.includes(password) || /password/i.test(command)), `${tree.length} processus`);
const logs = readdirSync(`${hote.data}/logs`).map((name) => readFileSync(`${hote.data}/logs/${name}`, 'utf8'));
check('aucun mot de passe dans les journaux', !logs.some((text) => [password, chosen, old].some((secret) => text.includes(secret))));
const listening = spawnSync('netstat.exe', ['-ano', '-p', 'TCP'], { encoding: 'utf8' }).stdout.split('\n').filter((line) => /LISTENING/.test(line));
const mine = new Set(tree.map((item) => String(item.id)));
const open = listening.map((line) => line.trim().split(/\s+/)).filter((parts) => mine.has(parts.at(-1)));
check('tous les ports limités à cette machine', open.length > 0 && open.every((parts) => parts[1].startsWith('127.0.0.1:')), open.map((parts) => parts[1]).join(', '));

// Un navigateur ouvre des connexions d'avance, sans rien y demander : elles ne doivent pas retenir l'arrêt.
const silent = connect(hote.port, '127.0.0.1').on('error', () => {});
await once(silent, 'connect');
start = performance.now();
await hote.stop();
const time = since(start);
await sleep(500);
check('arrêt complet, malgré une connexion muette', hote.tree().length === 0, time);
silent.destroy();
const postgres = hote.log('postgres');
check('base refermée proprement', /database system is shut down\s*$/.test(postgres));
check('aucune connexion coupée net', !/10054|unexpected EOF|terminating connection/.test(postgres), postgres.split('\n').filter((line) => /10054|unexpected EOF|terminating/.test(line)).slice(0, 2).join(' | '));

// Windows perd la clé des secrets quand un administrateur réinitialise le mot de passe de la session. Une fin abîmée a le
// même effet : ils ne se déchiffrent plus.
const lost = Object.fromEntries(Object.entries(secrets).map(([name, value]) => [name, `${value.slice(0, -8)}deadbeef`]));
writeFileSync(file, JSON.stringify(lost));
for (let turn = 1; turn <= 3; turn++) {
  start = performance.now();
  await hote.start();
  const up = since(start);
  if (turn === 1) {
    const renewed = JSON.parse(readFileSync(file, 'utf8'));
    const replaced = Object.keys(secrets).every((name) => renewed[name] !== secrets[name] && renewed[name] !== lost[name]);
    check('secrets devenus illisibles : remplacés, base et compte intacts', replaced && encrypted(renewed) && (await opens(chosen)), up);
    check('aucun nouveau secret dans le journal', !/ALTER ROLE|PASSWORD '/.test(hote.log('app') + hote.log('postgres')));
  }
  start = performance.now();
  await hote.stop();
  check(`cycle ${turn}`, hote.tree().length === 0, `démarrage ${up}, arrêt ${since(start)}`);
}
start = performance.now();
await hote.ask({ cmd: 'start' });
await sleep(1500);
await hote.stop();
check('arrêt demandé pendant un démarrage', hote.tree().length === 0, since(start));
const forced = hote.log('app').split('\n').filter((line) => line.includes('arrêt forcé'));
check('cinq arrêts, aucun forcé', forced.length === 0, forced.join(' | '));
const code = await hote.quit();
check('fermeture de l\'hôte', code === 0, `code ${code}`);
finish();