// Installs, updates, repairs and uninstalls the trial version, under the eyes of Windows. Started by test.ps1.
import assert from 'node:assert/strict';
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { checkGuide } from './guide.mjs';
import { Bench, NAME, PROGRAM, until } from '../tests/host/bench.mjs';

const [folder, photo, python, bundle, desktop, previous, current, broken, refused] = process.argv.slice(2);
const work = resolve(folder);
const home = join(work, 'Essai été');
/** Up to 4.0.1.6, the program was called "Vitrine": Windows knew it by another key, in folders of that name. */
const IDENTITIES = {
  former: { key: 'Vitrine.Essai.15477944', app: join(home, 'Programmes', 'Vitrine'), data: join(home, 'Données', 'Vitrine') },
  present: { key: `${NAME} Essai`, app: join(home, 'Programmes', NAME), data: join(home, 'Données', NAME) },
};
const present = IDENTITIES.present;
const start = /-|^4\.0\.1\.6$/.test(previous) ? IDENTITIES.former : present;
const temp = join(work, 'temp');
const aliases = join(work, 'aliases');
for (const path of [temp, aliases]) mkdirSync(path, { recursive: true });
const env = { ...process.env, TEMP: temp, TMP: temp, ProgramData: aliases, IWE_TRIAL_APP: present.app, VITRINE_TRIAL_APP: start.app };
const options = { windowsHide: true, env, timeout: 420000, encoding: 'utf8' };
const registry = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\';
const approved = registry + 'Explorer\\StartupApproved\\Run';
const product = `${NAME} Essai`;
const shortcut = {
  menu: join(process.env.APPDATA, 'Microsoft/Windows/Start Menu/Programs', product + '.lnk'),
  desktop: join(desktop, product + '.lnk'),
};
const LOOK = `[Console]::OutputEncoding = [Text.Encoding]::UTF8
$shell = New-Object -ComObject WScript.Shell
$target = { param($file) if (Test-Path -LiteralPath $file) { $shell.CreateShortcut($file).TargetPath } else { $null } }
$run = Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
@{ startup = $run.($env:LOOK_NAME); menu = & $target $env:LOOK_MENU; desktop = & $target $env:LOOK_DESKTOP } | ConvertTo-Json`;
/** What Windows will follow: startup, menu and desktop shortcuts. */
const traces = () => JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', LOOK],
  { ...options, env: { ...process.env, LOOK_NAME: product, LOOK_MENU: shortcut.menu, LOOK_DESKTOP: shortcut.desktop } }));
function reg(key, value) {
  const res = spawnSync('reg.exe',['query',key,...(value ? ['/v',value] : [])],options);
  if (res.error || ![0,1].includes(res.status)) throw res.error ?? Error('reg.exe');
  return res.status === 0;
}
const registered = ({ key }) => reg(`${registry}Uninstall\\${key}_is1`);
function clean() {
  for (const identity of Object.values(IDENTITIES)) assert(!registered(identity), identity.key);
  assert.deepEqual(traces(), { startup: null, menu: null, desktop: null });
  assert(!reg(approved, product));
}
clean();
assert(!existsSync(home));

const settings = { startup: { startServer: true }, limits: { cpuPercent: 25, playbackPercent: 25 } };
/** Library of the previous version, with its settings under the name of that time. */
async function library(data) {
  const bench = await Bench.create(start.app, data, settings);
  if (start === present) return bench;
  const file = join(data, 'config', 'settings.json');
  writeFileSync(join(data, 'config', 'vitrine.json'), readFileSync(file));
  unlinkSync(file);
  return Object.assign(new Bench(start.app, data, 'vitrine'), { port: bench.port });
}
/** The same library, once in the folder `data` and run by the present version. */
const taken = (bench, data = present.data) => Object.assign(new Bench(present.app, data), { port: bench.port, token: bench.token });
const installer = version => join(work, `Immich-Windows-Edition-Essai-${version}-x64.exe`);
for (const version of [previous, current, broken, refused]) assert(existsSync(installer(version)), version);

let sequence = 0;
function checkLaunch(log) {
  const text = readFileSync(log, 'utf8');
  const committed = text.search(/commit completed/i);
  assert(committed !== -1 && text.search(/launcher started/i) > committed,
    'The launcher must be started after the manifest is published.');
}
function run(version, ...args) {
  const log = join(work, `install-${++sequence}.log`);
  const began = Date.now();
  const result = spawnSync(installer(version), ['/LANG=fr','/SP-','/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',...args,'/LOG='+log],options);
  if (result.error) throw result.error;
  console.log('install', version, 'code', result.status, `${Math.round((Date.now() - began) / 1000)} s`);
  return { status: result.status, log };
}
function install(version, ...args) {
  const { status, log } = run(version, ...args);
  assert.equal(status, 0);
  checkLaunch(log);
}
const BOTH = '/TASKS=startup,desktopicon', REFUSED = '030000000000000000000000';
const into = ({ app, data }) => ['/DIR='+app, '/DATA='+data];
/** Like Task Manager: the registration stays, Windows no longer follows it. */
const refuseStartup = () =>
  execFileSync('reg.exe', ['add', approved, '/v', product, '/t', 'REG_BINARY', '/d', REFUSED, '/f'], options);
function panelInstall(version, mode) {
  execFileSync(python, ['-I', '-B', join(import.meta.dirname, 'wizard.py'), mode, installer(version), work, present.data],
    { ...options, stdio: 'inherit', timeout: 570000 });
  if (mode !== 'refusal') checkLaunch(join(work, 'captures', mode, 'wizard.log'));
}
const state = app => JSON.parse(readFileSync(join(app, 'install.json'), 'utf8'));
/** The server of `version` answers, and Windows finds the program of `identity` where it is. */
async function check(bench, version, identity = present, expected = {}) {
  let phase;
  const started = Date.now();
  const ok = await until(async () => {
    const status = await bench.status().catch(() => undefined);
    if (!status) return false;
    if (phase !== status.phase) {
      phase = status.phase;
      console.log('phase', phase, 'ms', Date.now() - started);
    }
    if (phase === 'failed') throw Error('Host failed: ' + status.message);
    try {
      const now = state(identity.app);
      return now.current === version && !now.pending && !now.trial && status.phase === 'running'
        && (await bench.api('GET','/server/ping')).res === 'pong';
    } catch { return false; }
  }, 600, 450);
  assert(ok, 'version or ping');
  const program = join(identity.app, PROGRAM);
  execFileSync(python, ['-I', '-B', join(import.meta.dirname, 'test-launch.py'), bench.instance, program],
    { ...options, stdio: 'inherit', timeout: 15000 });
  assert.equal(state(identity.app).data, bench.data);
  for (const each of Object.values(IDENTITIES)) assert.equal(registered(each), each === identity, each.key);
  assert.deepEqual(traces(), { startup: `"${program}" --background`, menu: program, desktop: program, ...expected });
  console.log('HTTP, registration, startup and shortcuts OK', version, Object.keys(expected).map(name => 'without ' + name).join(', '));
}
/** The photo of the account, its preview and its original. */
async function intact(bench, id) {
  assert.equal((await bench.api('GET','/assets/'+id)).id, id);
  assert(await until(() => bench.thumbnail(id), 60), 'preview');
  const answer = await fetch(`http://127.0.0.1:${bench.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${bench.token}` } });
  assert.deepEqual(Buffer.from(await answer.arrayBuffer()), readFileSync(photo));
  console.log('account, photo, preview and original OK');
}
/** Digest of each file of the panel, the guide and the licenses. */
function contents(root) {
  const files = {};
  for (const part of ['panel', 'guide', 'licences']) {
    for (const entry of readdirSync(join(root, part), { recursive: true, withFileTypes: true })) {
      if (!entry.isFile()) continue;
      const file = join(entry.parentPath, entry.name);
      files[relative(root, file)] = createHash('sha256').update(readFileSync(file)).digest('hex');
    }
  }
  return files;
}
/** Puts an extra file in each folder: the next installation must leave exactly those of the assembled program. */
function replacedFiles(app) {
  const before = contents(app);
  for (const part of ['panel', 'guide', 'licences']) writeFileSync(join(app, part, 'obsolete-test.txt'), 'test', { flag: 'wx' });
  return () => {
    const expected = contents(bundle);
    checkGuide(Object.keys(expected).filter(name => name.startsWith('guide')).map(name => name.slice(6).replaceAll('\\', '/')));
    assert.deepEqual(contents(present.app), expected);
    const changed = Object.keys(expected).filter(name => expected[name] !== before[name]).length;
    console.log('replacement checked', Object.keys(expected).length, 'matching files, of which', changed, 'new or changed');
  };
}
const uninstaller = app => readdirSync(join(app, 'setup')).filter(name => /^unins\d+\.exe$/i.test(name)).map(name => join(app, 'setup', name));
async function uninstall(bench, { app }, remove = false) {
  const [file, ...others] = uninstaller(app);
  assert.deepEqual(others, [], 'a single uninstaller');
  if (remove) {
    execFileSync(python,['-I','-B',join(import.meta.dirname,'wizard.py'),'remove',file,work,bench.data],
      { ...options, stdio: 'inherit' });
  } else {
    execFileSync(file, ['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/LOG='+join(work,`uninstall-${++sequence}.log`)],options);
  }
  assert(await until(() => !existsSync(app), 90, 300), 'program left behind');
  assert.equal(existsSync(bench.data),!remove);
  assert(!await bench.status().catch(() => undefined));
  clean();
  // Windows may also create its own Microsoft/Windows/Caches under the redirected ProgramData.
  assert.deepEqual(readdirSync(aliases).filter(name => name !== 'Microsoft'), []);
  console.log('uninstall, kept data', !remove);
}
const names = path => readdirSync(path).sort();

try {
  // The previous version, as the user has it: an account, a photo.
  const old = await library(start.data);
  install(previous, BOTH, ...into(start));
  await check(old, previous, start);
  assert(await until(async()=> (await old.status()).queues?.ready===true, 240, 450), 'worker');
  await old.admin();
  const id = await old.upload(photo);
  await intact(old, id);
  await old.idle();

  const verifyReplacement = replacedFiles(start.app);
  if (start !== present) {
    // A file open in the folder to rename: nothing is lost, and the next attempt succeeds.
    const held = openSync(join(start.app, 'guide', 'obsolete-test.txt'), 'r');
    assert.notEqual(run(current).status, 0);
    closeSync(held);
    await check(old, previous, start);
    console.log('folder held elsewhere: installation left as it was, and started again');
  }
  // As the panel does it.
  panelInstall(current, 'update');
  const bench = taken(old);
  await check(bench, current);
  verifyReplacement();
  await intact(bench, id);
  if (start !== present) {
    assert.deepEqual(names(join(home, 'Programmes')), [NAME]);
    assert.deepEqual(names(join(home, 'Données')), [NAME]);
    const left = readdirSync(home, { recursive: true }).filter(name => /vitrine/i.test(name) && !/\\logs\\/.test(name) && !name.includes(`\\versions\\${previous}\\`));
    assert.deepEqual(left, [], 'old name left');
    console.log('folders renamed, old registration removed');
  }

  panelInstall(refused, 'refusal');
  await check(bench, current);
  install(broken);
  await check(bench, current);
  await intact(bench, id);
  console.log('rollback OK');

  // A repair puts back neither the shortcut the user deleted nor the startup they turned off, even without the program.
  const verifyRepair = replacedFiles(present.app);
  unlinkSync(shortcut.desktop);
  refuseStartup();
  execFileSync(join(present.app, PROGRAM), ['quit', '--data', bench.data], options);
  assert(await until(() => { try { unlinkSync(join(present.app, PROGRAM)); return true; } catch { return false; } }, 20, 300));
  install(current);
  await check(bench, current, present, { desktop: null, startup: null });
  assert(!reg(approved, product));
  verifyRepair();
  // Page by page, the boxes start from there too. The application takes the language chosen in the first window.
  panelInstall(current, 'interactive');
  await check(bench, current, present, { desktop: null, startup: null });
  assert.equal(JSON.parse(readFileSync(join(bench.data, 'config', 'settings.json'), 'utf8')).language, 'fr');
  await uninstall(bench, present);

  // A library kept by the uninstaller of the previous version, then taken by a new installation. Chosen at installation,
  // the startup really is on, even after an old refusal.
  const second = { ...start, data: join(home, 'Autre', start === present ? NAME : 'Vitrine') };
  const kept = await library(second.data);
  install(previous, BOTH, ...into(second));
  await check(kept, previous, start);
  await kept.admin();
  const other = await kept.upload(photo);
  await intact(kept, other);
  await kept.idle();
  await uninstall(kept, start);
  refuseStartup();
  install(current, BOTH, '/DIR='+present.app, '/DATA='+kept.data);
  const again = taken(kept, join(home, 'Autre', NAME));
  await check(again, current);
  assert(!reg(approved, product));
  await intact(again, other);
  await uninstall(again, present, true);
  console.log('INSTALLATION OK');
} finally {
  if (reg(approved, product)) spawnSync('reg.exe', ['delete', approved, '/v', product, '/f'], options);
  for (const { app } of Object.values(IDENTITIES)) {
    if (!existsSync(join(app, 'install.json'))) continue;
    spawnSync(join(app, PROGRAM),['quit','--data',state(app).data],options);
    if (!existsSync(join(app, 'setup'))) continue;
    for (const file of uninstaller(app)) spawnSync(file,['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART'],options);
  }
  clean();
}
