// Switching the interface from one language to the other while the host is running: icon, menu, states, messages, log,
// command line.
// Usage: node language.mjs <program> <new data folder>
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { fileURLToPath } from 'node:url';
import { Bench, NAME, PROGRAM, check, finish, need, until } from './bench.mjs';

const [root, data] = process.argv.slice(2);
const config = `${data}/config/settings.json`;
const bench = await Bench.create(root, data);

/** Menu of the icon, as Windows sees it. Its first line is the state. */
const menu = () => {
  const script = fileURLToPath(new URL('icon.ps1', import.meta.url));
  const args = ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', script, '-Id', String(bench.host.pid), '-Menu'];
  return JSON.parse(spawnSync('powershell.exe', args, { encoding: 'utf8', windowsHide: true }).stdout);
};
const names = () => menu().items.map((item) => item.text).join(' | ');
const command = (...args) => {
  const { stdout, stderr } = spawnSync(`${bench.root}/${PROGRAM}`, [...args, '--data', bench.data], { encoding: 'utf8', windowsHide: true });
  return (stdout + stderr).trim();
};
const labels = async () => (await bench.status()).components.map((item) => item.label).join(', ');

const menus = {
  fr: 'Arrêté | Ouvrir Immich | Panneau de contrôle | Démarrer le serveur | Arrêter le serveur | Redémarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter',
  en: 'Running | Open Immich | Control panel | Start the server | Stop the server | Restart the server | Background work | Start with Windows | Logs | Quit',
};

await bench.launch(['--background']);
need('icon shown near the clock', await until(() => menu().icon, 10, 500));
check('French: state', (await bench.status()).language === 'fr');
check('French: menu of the icon', names() === menus.fr, names());
check('French: command line', /^État +stopped/.test(command('status')), command('status').split('\n')[0]);

await bench.start();
check('French: services', (await labels()).includes('Base de données'), await labels());
const services = bench.services();

await bench.save({ language: 'en' });
check('English: state', (await bench.status()).language === 'en');
check('English: menu of the icon', names() === menus.en, names());
check('English: services, as soon as it changes', (await labels()) === 'Immich, Background work, Database, Job queue', await labels());
check('English: command line', /^State +running/.test(command('status')), command('status').split('\n')[0]);
check('anglais : aide', command('help').startsWith(`${NAME} — photo server for Windows`));
const refused = await bench.ask({ cmd: 'inconnue' }).then(() => '', (error) => error.message);
check('English: error of the command pipe', refused !== '' && !/[éèàù]/.test(refused), refused);
check('changing language restarts nothing', bench.services() === services);
check('the choice is written', JSON.parse(readFileSync(config, 'utf8')).language === 'en');
await bench.stop();

// A busy port: the failure message is born in the language of the moment.
const busy = createServer().listen(bench.port, '127.0.0.1');
await bench.ask({ cmd: 'start' });
await bench.phase('failed', 60);
const failure = (await bench.status()).message;
check('English: failure message', failure.includes(String(bench.port)) && /port/i.test(failure) && !/déjà|autre programme/.test(failure), failure);
busy.close();
const lines = bench.log('app').trim().split(/\r?\n/);
check('log: French then English', /[éèà]/.test(lines[0] + lines[1]) && !/[éèà]/.test(lines.at(-1)), lines.at(-1));

const wrong = await bench.save({ language: 'de' }).then(() => 'accepted', (error) => error.message);
check('an unknown language is refused', wrong !== 'accepted' && (await bench.status()).language === 'en', wrong);

const before = await bench.quit();
check('clean stop', before === 0, String(before));

// Without a choice, it is the display language of Windows.
const settings = JSON.parse(readFileSync(config, 'utf8'));
delete settings.language;
writeFileSync(config, JSON.stringify(settings));
const windows = spawnSync('powershell.exe', ['-NoProfile', '-Command', '(Get-UICulture).TwoLetterISOLanguageName'], { encoding: 'utf8', windowsHide: true }).stdout.trim();
await bench.launch(['--background']);
const chosen = (await bench.status()).language;
check('without a choice: the language of Windows', chosen === (windows === 'fr' ? 'fr' : 'en'), `Windows "${windows}", host "${chosen}"`);
await bench.quit();
finish();
