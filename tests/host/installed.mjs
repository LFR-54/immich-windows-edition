// The installation as the user sees it: normal location, first opening, start with the session, panel,
// uninstall. Only with the trial installer, which has another name and another identifier.
// Usage: node installed.mjs <Immich-Windows-Edition-Essai-…-x64.exe> <new data folder> <folder for the images>
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Bench, NAME, PANEL, PROGRAM, check, finish, need, since, until } from './bench.mjs';

const [setup, data, images] = process.argv.slice(2).map((path) => resolve(path));
need('trial installer', basename(setup).startsWith('Immich-Windows-Edition-Essai-'), basename(setup));
mkdirSync(images, { recursive: true });
const trial = `${NAME} Essai`;
const [program, viewer] = [PROGRAM, PANEL].map((file) => basename(file, '.exe'));
const app = join(process.env.LOCALAPPDATA, 'Programs', trial);
const link = join(process.env.APPDATA, `Microsoft/Windows/Start Menu/Programs/${trial}.lnk`);
const CURRENT = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion';
const registry = (key, ...args) => spawnSync('reg.exe', ['query', `${CURRENT}\\${key}`, ...args], { encoding: 'utf8', windowsHide: true });
const autostart = () => /REG_SZ\s+(.*)/.exec(registry('Run', '/v', trial).stdout)?.[1].trim();
const registered = () => registry('Uninstall\\Vitrine.Essai.15477944_is1').status === 0;
const powershell = (...args) =>
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', ...args], { encoding: 'utf8', windowsHide: true }).trim();
const load = () => `computer at ${powershell('-Command', '(Get-CimInstance Win32_Processor).LoadPercentage')} %`;
/** Processes started from the installation folder. */
const running = () =>
  JSON.parse(powershell('-Command', `ConvertTo-Json -Compress @(Get-Process | Where-Object { $_.Path -like '${app}\\*' } | ForEach-Object { @{ id = $_.Id; name = $_.Name } })`) || '[]');
const host = () => running().find((item) => item.name === program);
const look = (...args) => JSON.parse(powershell('-File', fileURLToPath(new URL('icon.ps1', import.meta.url)), '-Id', String(host().id), ...args));

need('no trial already installed', !existsSync(app) && !existsSync(link) && !autostart() && !registered());
const bench = await Bench.create(app, data, { startup: { startServer: true } });
const answers = () => fetch(`http://127.0.0.1:${bench.port}/api/server/ping`).then((response) => response.ok, () => false);

let start = performance.now();
const quiet = ['/LANG=fr', '/SP-', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'];
const installed = spawnSync(setup, [...quiet, `/DATA=${data}`], { windowsHide: true, timeout: 600_000 });
need('installation at the normal location', installed.status === 0 && existsSync(`${app}/${PROGRAM}`), `${since(start)}, ${load()}, ${app}`);
start = performance.now();
need('Immich answers without any other step', await until(answers, 300, 250), `${since(start)} after the installer, ${load()}`);
check('Start menu shortcut', existsSync(link));
const command = autostart();
check('start with Windows registered', command?.toLowerCase() === `"${app}\\${PROGRAM}" --background`.toLowerCase(), command);

const quit = () => spawnSync(`${app}/${PROGRAM}`, ['quit'], { windowsHide: true, timeout: 120_000 }).status;
check('"quit" finds the chosen data by itself', quit() === 0 && (await until(() => running().length === 0, 15)));

// The exact command that Windows will run at sign-in.
const open = (line) => spawn(line, { shell: true, detached: true, stdio: 'ignore', windowsHide: true }).unref();
start = performance.now();
open(command);
need('sign-in command: Immich answers', await until(answers, 180, 250), `${since(start)}, ${load()}`);
check('icon near the clock, without a window', (await until(() => look().icon, 10, 500)) && !running().some((item) => item.name === viewer));
const menu = look('-Image', join(images, 'installe-menu.png')).items.filter((item) => item.enabled).map((item) => item.text);
check('menu of the running server', menu.includes('Ouvrir Immich') && menu.includes('Arrêter le serveur'), menu.join(' | '));

// Opening the shortcut while the host is already running shows the panel, without a second server.
const { id } = host();
open(`"${app}\\${PROGRAM}"`);
const panel = await until(() => running().find((item) => item.name === viewer), 20);
const shown = panel && powershell('-Command', `$p = Get-Process -Id ${panel.id}; for ($i = 0; $i -lt 200 -and [long]$p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; $p.MainWindowTitle; [void]$p.CloseMainWindow()`);
check('a second opening shows the panel', shown === NAME && host().id === id, shown);
await until(() => !running().some((item) => item.name === viewer), 15);
const memory = (await bench.status()).components.map((item) => `${item.label} ${item.privateMb} Mo`).join(', ');
console.log(`       ${memory}`);

start = performance.now();
const uninstaller = readdirSync(`${app}/setup`).find((name) => /^unins\d+\.exe$/.test(name));
const removed = spawnSync(`${app}/setup/${uninstaller}`, ['/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'], { windowsHide: true, timeout: 300_000 });
check('uninstall while the host is running', removed.status === 0 && (await until(() => !existsSync(app), 30)), since(start));
check('no process, shortcut, startup or registration left', running().length === 0 && !existsSync(link) && !autostart() && !registered());
check('library kept', readFileSync(`${data}/db/PG_VERSION`, 'utf8').trim() === '19' && existsSync(`${data}/config/vitrine.json`));
finish();