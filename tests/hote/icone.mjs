// L'icône près de l'horloge et chaque entrée de son menu, dans la vraie session Windows.
// Usage : node icone.mjs <programme> <dossier de données neuf> <dossier des images>
// « Ouvrir Immich » n'est pas cliquée : elle ouvrirait le navigateur de l'utilisateur. Seul son état est vérifié.
// « Démarrer avec Windows » ne l'est pas non plus si une vraie installation tient déjà cette valeur du registre.
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Hote, NAME, PANEL, PROGRAM, check, finish, need, until } from './banc.mjs';

const [root, data, images] = process.argv.slice(2);
mkdirSync(images, { recursive: true });
const RUN = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run';
/** Où le Gestionnaire des tâches écrit ce que l'utilisateur y désactive. */
const APPROVED = RUN.replace('\\Run', '\\Explorer\\StartupApproved\\Run');
const powershell = (...args) =>
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', ...args], { encoding: 'utf8', windowsHide: true });
const look = (...args) => JSON.parse(powershell('-File', fileURLToPath(new URL('icone.ps1', import.meta.url)), '-Id', String(hote.host.pid), ...args));
const click = (entry) => look('-Choix', entry);
const value = (key) => {
  try {
    return /REG_(?:SZ|BINARY)\s+(.*)/.exec(execFileSync('reg.exe', ['query', key, '/v', NAME], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }))?.[1].trim();
  } catch {
    return undefined;
  }
};
/** Commande lancée avec Windows, si elle est inscrite. */
const autostart = () => value(RUN);
/** Entrées actives du menu, dans l'ordre. */
const active = ({ items }) => items.filter((item) => item.enabled).map((item) => item.text).join(' | ');

const kept = autostart();
const hote = await Hote.create(root, data);
await hote.launch(['--background']);
need('icône affichée près de l\'horloge', await until(() => look().icon, 10, 500));
const closed = look('-Image', resolve(images, 'menu-arrete.png'));
check('serveur arrêté : seules les entrées utiles sont actives',
  active(closed) === 'Panneau de contrôle | Démarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter', active(closed));
check('un clic sur l\'icône ouvre le panneau, en gras dans le menu', closed.items.find((item) => item.default)?.text === 'Panneau de contrôle');

click('Démarrer le serveur');
await hote.phase('running', 120);
check('« Démarrer le serveur »', true, 'en marche');
await hote.admin();
await until(async () => hote.component(await hote.status(), 'microservices')?.running, 60);
const open = look('-Image', resolve(images, 'menu-marche.png'));
check('serveur en marche : seules les entrées utiles sont actives',
  active(open) === 'Ouvrir Immich | Panneau de contrôle | Arrêter le serveur | Redémarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter', active(open));

const paused = (reason) => until(async () => (await hote.status()).paused === reason, 10);
click('Traitements/Mettre en pause une heure');
check('« Mettre en pause une heure »', await paused('user'), `jusqu'à ${(await hote.status()).pausedUntil}`);
click('Traitements/Reprendre');
check('« Reprendre »', await paused(null));
click('Traitements/Mettre en pause jusqu\'à nouvel ordre');
check('« Mettre en pause jusqu\'à nouvel ordre »', (await paused('user')) && (await hote.status()).pausedUntil === null);
click('Traitements/Reprendre');
check('« Reprendre », seconde fois', await paused(null));

const before = hote.services();
click('Redémarrer le serveur');
await until(async () => (await hote.status()).phase !== 'running', 10, 50);
await hote.phase('running', 120);
check('« Redémarrer le serveur »', hote.services() !== before, 'nouveaux processus, en marche');

if (kept === undefined && value(APPROVED) === undefined) {
  const ticked = () => look('-Menu').items.find((item) => item.text === 'Démarrer avec Windows')?.checked;
  click('Démarrer avec Windows');
  const command = await until(autostart, 5);
  check('« Démarrer avec Windows », coché', command?.toLowerCase() === `"${hote.root}\\${PROGRAM}" --background`.toLowerCase(), command);
  check('la coche se voit dans le menu', ticked());
  execFileSync('reg.exe', ['add', APPROVED, '/v', NAME, '/t', 'REG_BINARY', '/d', '030000000000000000000000', '/f'], { stdio: 'ignore' });
  check('désactivé depuis le Gestionnaire des tâches : la coche disparaît', !ticked());
  click('Démarrer avec Windows');
  check('coché de nouveau : Windows le lancera bien', await until(() => value(APPROVED) === undefined, 5) && autostart() === command && ticked());
  click('Démarrer avec Windows');
  check('« Démarrer avec Windows », décoché', await until(() => autostart() === undefined, 5));
} else {
  console.log('SAUTÉ  « Démarrer avec Windows » : une vraie installation tient déjà cette valeur');
}

click('Panneau de contrôle');
const panels = () => hote.tree().filter((item) => item.name === PANEL);
const panel = await until(() => panels()[0], 15);
const title = panel && powershell('-Command', `$p = Get-Process -Id ${panel.id}; for ($i = 0; $i -lt 150 -and [long]$p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; $p.MainWindowTitle; [math]::Round(((Get-Date) - $p.StartTime).TotalSeconds, 1).ToString([cultureinfo]::InvariantCulture); [void]$p.CloseMainWindow()`).trim().split(/\r?\n/);
check('« Panneau de contrôle »', title?.[0] === NAME, `fenêtre visible après ${title?.[1]} s`);
check('panneau fermé, plus rien en mémoire', await until(() => panels().length === 0, 15));

click('Journaux');
const folder = resolve(data, 'logs');
const explorer = `$f = [uri]'${folder}'; $w = $null; for ($i = 0; $i -lt 40 -and -not $w; $i++) { Start-Sleep -Milliseconds 250; $w = (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.LocationURL -eq $f.AbsoluteUri } }; if ($w) { $w.LocationURL; $w.Quit() }`;
const shown = powershell('-Command', explorer).trim();
check('« Journaux »', shown !== '', shown);

click('Arrêter le serveur');
await hote.phase('stopped', 90);
check('« Arrêter le serveur »', hote.tree().length === 0, 'plus aucun processus');
click('Quitter');
check('« Quitter »', (await Promise.race([hote.exited, until(() => false, 15).then(() => 'toujours là')])) === 0);
check('démarrage avec Windows laissé comme avant l\'essai', autostart() === kept, kept);
finish();
