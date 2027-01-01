// Passage de l'interface d'une langue à l'autre, pendant que l'hôte tourne : icône, menu, états, messages, journal,
// ligne de commande.
// Usage : node langue.mjs <programme> <dossier de données neuf>
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { fileURLToPath } from 'node:url';
import { Hote, NAME, PROGRAM, check, finish, need, until } from './banc.mjs';

const [root, data] = process.argv.slice(2);
const config = `${data}/config/vitrine.json`;
const hote = await Hote.create(root, data);

/** Menu de l'icône, vu par Windows. Sa première ligne est l'état. */
const menu = () => {
  const script = fileURLToPath(new URL('icone.ps1', import.meta.url));
  const args = ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', script, '-Id', String(hote.host.pid), '-Menu'];
  return JSON.parse(spawnSync('powershell.exe', args, { encoding: 'utf8', windowsHide: true }).stdout);
};
const names = () => menu().items.map((item) => item.text).join(' | ');
const command = (...args) => {
  const { stdout, stderr } = spawnSync(`${hote.root}/${PROGRAM}`, [...args, '--data', hote.data], { encoding: 'utf8', windowsHide: true });
  return (stdout + stderr).trim();
};
const labels = async () => (await hote.status()).components.map((item) => item.label).join(', ');

const menus = {
  fr: 'Arrêté | Ouvrir Immich | Panneau de contrôle | Démarrer le serveur | Arrêter le serveur | Redémarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter',
  en: 'Running | Open Immich | Control panel | Start the server | Stop the server | Restart the server | Background work | Start with Windows | Logs | Quit',
};

await hote.launch(['--background']);
need('icône affichée près de l\'horloge', await until(() => menu().icon, 10, 500));
check('français : état', (await hote.status()).language === 'fr');
check('français : menu de l\'icône', names() === menus.fr, names());
check('français : ligne de commande', /^État +stopped/.test(command('status')), command('status').split('\n')[0]);

await hote.start();
check('français : services', (await labels()).includes('Base de données'), await labels());
const services = hote.services();

await hote.save({ language: 'en' });
check('anglais : état', (await hote.status()).language === 'en');
check('anglais : menu de l\'icône', names() === menus.en, names());
check('anglais : services, dès le changement', (await labels()) === 'Immich, Background work, Database, Job queue', await labels());
check('anglais : ligne de commande', /^State +running/.test(command('status')), command('status').split('\n')[0]);
check('anglais : aide', command('help').startsWith(`${NAME} — photo server for Windows`));
const refused = await hote.ask({ cmd: 'inconnue' }).then(() => '', (error) => error.message);
check('anglais : erreur du canal de commande', refused !== '' && !/[éèàù]/.test(refused), refused);
check('changer de langue ne redémarre rien', hote.services() === services);
check('le choix est écrit', JSON.parse(readFileSync(config, 'utf8')).language === 'en');
await hote.stop();

// Un port occupé : le message de panne naît dans la langue du moment.
const busy = createServer().listen(hote.port, '127.0.0.1');
await hote.ask({ cmd: 'start' });
await hote.phase('failed', 60);
const failure = (await hote.status()).message;
check('anglais : message de panne', failure.includes(String(hote.port)) && /port/i.test(failure) && !/déjà|autre programme/.test(failure), failure);
busy.close();
const lines = hote.log('app').trim().split(/\r?\n/);
check('journal : français puis anglais', /[éèà]/.test(lines[0] + lines[1]) && !/[éèà]/.test(lines.at(-1)), lines.at(-1));

const wrong = await hote.save({ language: 'de' }).then(() => 'accepté', (error) => error.message);
check('une langue inconnue est refusée', wrong !== 'accepté' && (await hote.status()).language === 'en', wrong);

const before = await hote.quit();
check('arrêt propre', before === 0, String(before));

// Sans choix, c'est la langue d'affichage de Windows.
const settings = JSON.parse(readFileSync(config, 'utf8'));
delete settings.language;
writeFileSync(config, JSON.stringify(settings));
const windows = spawnSync('powershell.exe', ['-NoProfile', '-Command', '(Get-UICulture).TwoLetterISOLanguageName'], { encoding: 'utf8', windowsHide: true }).stdout.trim();
await hote.launch(['--background']);
const chosen = (await hote.status()).language;
check('sans choix : la langue de Windows', chosen === (windows === 'fr' ? 'fr' : 'en'), `Windows « ${windows} », hôte « ${chosen} »`);
await hote.quit();
finish();
