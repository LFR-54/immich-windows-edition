// The icon near the clock and each entry of its menu, in the real Windows session.
// Usage: node icon.mjs <program> <new data folder> <folder for the images>
// "Ouvrir Immich" is not clicked: it would open the user's browser. Only its state is checked.
// Nor is "Démarrer avec Windows" if a real installation already holds this registry value.
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Bench, NAME, PANEL, PROGRAM, check, finish, need, until } from './bench.mjs';

const [root, data, images] = process.argv.slice(2);
mkdirSync(images, { recursive: true });
const RUN = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run';
/** Where Task Manager writes what the user turns off in it. */
const APPROVED = RUN.replace('\\Run', '\\Explorer\\StartupApproved\\Run');
const powershell = (...args) =>
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', ...args], { encoding: 'utf8', windowsHide: true });
const look = (...args) => JSON.parse(powershell('-File', fileURLToPath(new URL('icon.ps1', import.meta.url)), '-Id', String(bench.host.pid), ...args));
const click = (entry) => look('-Choix', entry);
const value = (key) => {
  try {
    return /REG_(?:SZ|BINARY)\s+(.*)/.exec(execFileSync('reg.exe', ['query', key, '/v', NAME], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }))?.[1].trim();
  } catch {
    return undefined;
  }
};
/** Command started with Windows, if it is registered. */
const autostart = () => value(RUN);
/** Active entries of the menu, in order. */
const active = ({ items }) => items.filter((item) => item.enabled).map((item) => item.text).join(' | ');

const kept = autostart();
const bench = await Bench.create(root, data);
await bench.launch(['--background']);
need('icon shown near the clock', await until(() => look().icon, 10, 500));
const closed = look('-Image', resolve(images, 'menu-arrete.png'));
check('server stopped: only the useful entries are active',
  active(closed) === 'Panneau de contrôle | Démarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter', active(closed));
check('a click on the icon opens the panel, in bold in the menu', closed.items.find((item) => item.default)?.text === 'Panneau de contrôle');

click('Démarrer le serveur');
await bench.phase('running', 120);
check('« Démarrer le serveur »', true, 'running');
await bench.admin();
await until(async () => bench.component(await bench.status(), 'microservices')?.running, 60);
const open = look('-Image', resolve(images, 'menu-marche.png'));
check('server running: only the useful entries are active',
  active(open) === 'Ouvrir Immich | Panneau de contrôle | Arrêter le serveur | Redémarrer le serveur | Traitements | Démarrer avec Windows | Journaux | Quitter', active(open));

const paused = (reason) => until(async () => (await bench.status()).paused === reason, 10);
click('Traitements/Mettre en pause une heure');
check('« Mettre en pause une heure »', await paused('user'), `until ${(await bench.status()).pausedUntil}`);
click('Traitements/Reprendre');
check('« Reprendre »', await paused(null));
click('Traitements/Mettre en pause jusqu\'à nouvel ordre');
check('« Mettre en pause jusqu\'à nouvel ordre »', (await paused('user')) && (await bench.status()).pausedUntil === null);
click('Traitements/Reprendre');
check('« Reprendre », second time', await paused(null));

const before = bench.services();
click('Redémarrer le serveur');
await until(async () => (await bench.status()).phase !== 'running', 10, 50);
await bench.phase('running', 120);
check('« Redémarrer le serveur »', bench.services() !== before, 'new processes, running');

if (kept === undefined && value(APPROVED) === undefined) {
  const ticked = () => look('-Menu').items.find((item) => item.text === 'Démarrer avec Windows')?.checked;
  click('Démarrer avec Windows');
  const command = await until(autostart, 5);
  check('« Démarrer avec Windows », checked', command?.toLowerCase() === `"${bench.root}\\${PROGRAM}" --background`.toLowerCase(), command);
  check('the check mark shows in the menu', ticked());
  execFileSync('reg.exe', ['add', APPROVED, '/v', NAME, '/t', 'REG_BINARY', '/d', '030000000000000000000000', '/f'], { stdio: 'ignore' });
  check('turned off in Task Manager: the check mark disappears', !ticked());
  click('Démarrer avec Windows');
  check('checked again: Windows will start it', await until(() => value(APPROVED) === undefined, 5) && autostart() === command && ticked());
  click('Démarrer avec Windows');
  check('« Démarrer avec Windows », unchecked', await until(() => autostart() === undefined, 5));
} else {
  console.log('SKIPPED « Démarrer avec Windows »: a real installation already holds this value');
}

click('Panneau de contrôle');
const panels = () => bench.tree().filter((item) => item.name === PANEL);
const panel = await until(() => panels()[0], 15);
const title = panel && powershell('-Command', `$p = Get-Process -Id ${panel.id}; for ($i = 0; $i -lt 150 -and [long]$p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; $p.MainWindowTitle; [math]::Round(((Get-Date) - $p.StartTime).TotalSeconds, 1).ToString([cultureinfo]::InvariantCulture); [void]$p.CloseMainWindow()`).trim().split(/\r?\n/);
check('« Panneau de contrôle »', title?.[0] === NAME, `window visible after ${title?.[1]} s`);
check('panel closed, nothing left in memory', await until(() => panels().length === 0, 15));

click('Journaux');
const folder = resolve(data, 'logs');
const explorer = `$f = [uri]'${folder}'; $w = $null; for ($i = 0; $i -lt 40 -and -not $w; $i++) { Start-Sleep -Milliseconds 250; $w = (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_.LocationURL -eq $f.AbsoluteUri } }; if ($w) { $w.LocationURL; $w.Quit() }`;
const shown = powershell('-Command', explorer).trim();
check('« Journaux »', shown !== '', shown);

click('Arrêter le serveur');
await bench.phase('stopped', 90);
check('« Arrêter le serveur »', bench.tree().length === 0, 'no process left');
click('Quitter');
check('« Quitter »', (await Promise.race([bench.exited, until(() => false, 15).then(() => 'still there')])) === 0);
check('start with Windows left as it was before the test', autostart() === kept, kept);
finish();
