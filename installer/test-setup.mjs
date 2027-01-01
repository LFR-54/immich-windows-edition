import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { checkGuide } from './guide.mjs';
import { Bench, NAME, PROGRAM, until } from '../tests/host/bench.mjs';

const [folder, photo, python, bundle, desktop] = process.argv.slice(2);
const work = resolve(folder);
const app = join(work, 'Essai été', 'Programme');
const data = join(work, 'Essai été', 'Photothèque');
const state = () => JSON.parse(readFileSync(join(app, 'install.json'), 'utf8'));
const temp = join(work, 'temp');
const aliases = join(work, 'aliases');
for (const path of [temp, aliases]) mkdirSync(path, { recursive: true });
const env = { ...process.env, TEMP: temp, TMP: temp, ProgramData: aliases, VITRINE_TRIAL_APP: app };
const registry = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\';
const trial = registry + 'Uninstall\\Vitrine.Essai.15477944_is1';
const approved = registry + 'Explorer\\StartupApproved\\Run';
const programs = join(process.env.APPDATA, 'Microsoft/Windows/Start Menu/Programs');
const NEW = { name: NAME + ' Essai', file: PROGRAM }, OLD = { name: 'Vitrine Essai', file: 'Vitrine.exe' };
const shortcut = { menu: ({ name }) => join(programs, name + '.lnk'), desktop: ({ name }) => join(desktop, name + '.lnk') };
const LOOK = `[Console]::OutputEncoding = [Text.Encoding]::UTF8
$shell = New-Object -ComObject WScript.Shell
$target = { param($file) if (Test-Path -LiteralPath $file) { $shell.CreateShortcut($file).TargetPath } else { $null } }
$run = Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
@{ startup = $run.($env:LOOK_NAME); menu = & $target $env:LOOK_MENU; desktop = & $target $env:LOOK_DESKTOP } | ConvertTo-Json`;
/** Traces of one of the two names, as Windows will follow them: program, startup, menu and desktop shortcuts. */
function traces(product) {
  const look = { LOOK_NAME: product.name, LOOK_MENU: shortcut.menu(product), LOOK_DESKTOP: shortcut.desktop(product) };
  const seen = JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', LOOK],
    { ...options, env: { ...process.env, ...look } }));
  const program = join(app, product.file);
  return { ...seen, program: existsSync(program) ? program : null };
}
const absent = { program: null, startup: null, menu: null, desktop: null };
function complete({ file }) {
  const program = join(app, file);
  return { program, startup: `"${program}" --background`, menu: program, desktop: program };
}
const options = { windowsHide: true, env, timeout: 420000, encoding: 'utf8' };
function reg(key, value) {
  const res = spawnSync('reg.exe',['query',key,...(value ? ['/v',value] : [])],options);
  if (res.error || ![0,1].includes(res.status)) throw res.error ?? Error('reg.exe');
  return res.status === 0;
}
function clean() {
  assert(!reg(trial));
  for (const each of [NEW, OLD]) {
    assert.deepEqual(traces(each), absent, each.name);
    assert(!reg(approved, each.name));
  }
}
clean();
assert(!existsSync(app) && !existsSync(data));
const h = await Bench.create(app, data, { startup: { startServer: true }, limits: { cpuPercent: 25, playbackPercent: 25 } });
/**
 * The three trial installers, by their exact name: a real one would go after the user's installation. A version
 * already delivered keeps the name it had, and the way its number is written: 4.0.1-1 instead of 4.0.1.1.
 */
const trials = readdirSync(work).filter(name => name.endsWith('-x64.exe')).map(name => {
  const [, product, version] = /^(Vitrine Essai|Immich-Windows-Edition-Essai)-(4\.0\.1[.-][123])-x64\.exe$/.exec(name) ?? assert.fail(name);
  return { version, file: join(work, name), identity: product === OLD.name ? OLD : NEW };
}).sort((a, b) => a.version.at(-1) - b.version.at(-1));
assert.deepEqual(trials.map(({ version }) => version.at(-1)), ['1', '2', '3']);
const identity = n => trials[n - 1].identity, installer = n => trials[n - 1].file, release = n => trials[n - 1].version;
let sequence = 0;
function checkLaunch(log) {
  const text = readFileSync(log, 'utf8');
  const committed = text.search(/commit completed/i);
  assert(committed !== -1 && text.search(/launcher started/i) > committed,
    'The launcher must be started after the manifest is published.');
}
function install(n, ...tasks) {
  const result = spawnSync(installer(n), ['/LANG=fr','/SP-','/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',...tasks,
    '/DIR='+app,'/DATA='+data,'/LOG='+join(work,'install-'+(++sequence)+'.log')],options);
  console.log('install', n, result.status);
  if (result.error) throw result.error;
  assert.equal(result.status,0);
  checkLaunch(join(work,'install-'+sequence+'.log'));
}
const BOTH = '/TASKS=startup,desktopicon', REFUSED = '030000000000000000000000';
/** Like Task Manager: the registration stays, Windows no longer follows it. */
const refuseStartup = ({ name }) =>
  execFileSync('reg.exe', ['add', approved, '/v', name, '/t', 'REG_BINARY', '/d', REFUSED, '/f'], options);
const isRefused = ({ name }) => spawnSync('reg.exe', ['query', approved, '/v', name], options).stdout.includes(REFUSED);
function panelInstall(n, mode) {
  execFileSync(python, ['-I', '-B', join(import.meta.dirname, 'wizard.py'), mode, installer(n), work, data],
    { ...options, stdio: 'inherit', timeout: 570000 });
  if (mode !== 'refusal') checkLaunch(join(work, 'captures', mode, 'wizard.log'));
  console.log(mode, n, 'language, options and folders taken over');
}
async function check(n, expected = {}) {
  let phase;
  const started = Date.now();
  const ok = await until(async () => {
    const status = await h.status().catch(() => undefined);
    if (!status) return false;
    if (phase !== status.phase) {
      phase = status.phase;
      console.log('phase', phase, 'ms', Date.now() - started);
    }
    if (phase === 'failed') throw Error('Host failed: ' + status.message);
    try {
      const current = state();
      return current.current === release(n) && !current.pending && !current.trial && status.phase === 'running'
        && (await h.api('GET','/server/ping')).res === 'pong';
    } catch { return false; }
  }, 600, 450);
  assert(ok, 'version or ping');
  console.log('HTTP OK', state().current);
  execFileSync(python, ['-I', '-B', join(import.meta.dirname, 'test-launch.py'), h.instance, join(app, identity(n).file)],
    { ...options, stdio: 'inherit', timeout: 15000 });
  assert(reg(trial));
  const current = identity(n), other = current === NEW ? OLD : NEW;
  assert.deepEqual(traces(current), { ...complete(current), ...expected }, current.name);
  assert.deepEqual(traces(other), absent, other.name);
  console.log('program, startup and shortcuts only under the name', current.name, Object.keys(expected).map(name => 'without ' + name).join(', '));
}
/** Digest of each file of the panel and the guide. */
function contents(root) {
  const files = {};
  for (const part of ['panel', 'guide']) {
    for (const entry of readdirSync(join(root, part), { recursive: true, withFileTypes: true })) {
      if (!entry.isFile()) continue;
      const file = join(entry.parentPath, entry.name);
      files[relative(root, file)] = createHash('sha256').update(readFileSync(file)).digest('hex');
    }
  }
  return files;
}
/** Puts an extra file in each folder: the next installation must leave exactly those of the assembled program. */
function replacedFiles() {
  const before = contents(app);
  writeFileSync(join(app, 'panel', 'obsolete-test.dll'), 'test', { flag: 'wx' });
  writeFileSync(join(app, 'guide', 'old-page-test.html'), 'test', { flag: 'wx' });
  return () => {
    const expected = contents(bundle);
    checkGuide(Object.keys(expected).filter(name => name.startsWith('guide')).map(name => name.slice(6).replaceAll('\\', '/')));
    assert.deepEqual(contents(app), expected);
    const changed = Object.keys(expected).filter(name => expected[name] !== before[name]).length;
    console.log('replacement checked', Object.keys(expected).length, 'matching files, of which', changed, 'new or changed');
  };
}
async function uninstall(remove) {
  const file = join(app,'setup',readdirSync(join(app,'setup')).find(f => /^unins\d+\.exe$/i.test(f)));
  if (remove) {
    execFileSync(python,['-I','-B',join(import.meta.dirname,'wizard.py'),'remove',file,work,data],
      { ...options, stdio: 'inherit' });
  } else {
    execFileSync(file, ['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/LOG='+join(work,'uninstall.log')],options);
  }
  assert(await until(() => !existsSync(app), 90, 300), 'program left behind');
  assert.equal(existsSync(data),!remove);
  assert(!await h.status().catch(() => undefined));
  clean();
  // Windows may also create its own Microsoft/Windows/Caches under the redirected ProgramData.
  assert.deepEqual(readdirSync(aliases).filter(name => name !== 'Microsoft'), []);
  console.log('uninstall, kept data', !remove);
}
try {
  install(1, BOTH);
  await check(1);
  assert(await until(async()=> (await h.status()).queues?.ready===true, 240, 450), 'worker');
  await h.admin();
  const id = await h.upload(photo);
  assert(await until(() => h.thumbnail(id), 60));
  console.log('account + photo OK');
  const verifyReplacement = replacedFiles();
  panelInstall(2, 'update');
  await check(2);
  verifyReplacement();
  assert.equal((await h.api('GET','/assets/'+id)).id,id);
  panelInstall(1, 'refusal');
  await check(2);
  install(3);
  await check(2);
  assert.equal((await h.api('GET','/assets/'+id)).id,id);
  console.log('rollback + photo OK');
  // A repair puts back neither the shortcut the user deleted nor the startup they turned off.
  const verifyRepair = replacedFiles();
  unlinkSync(shortcut.desktop(NEW));
  refuseStartup(NEW);
  install(2);
  await check(2, { desktop: null });
  assert(isRefused(NEW));
  verifyRepair();
  await uninstall(false);
  // Startup turned off and shortcut deleted under the old name: an update does not put them back, whether it is
  // silent or done page by page while keeping the boxes as the wizard offers them. And if the old program
  // has disappeared, the rest follows all the same.
  for (const { silent, lost } of [{ silent: true }, { silent: true, lost: true }, { silent: false }]) {
    const from = identity(1);
    install(1, BOTH);
    await check(1);
    unlinkSync(shortcut.desktop(from));
    if (lost) {
      execFileSync(join(app, from.file), ['quit', '--data', data], options);
      assert(await until(() => { try { unlinkSync(join(app, from.file)); return true; } catch { return false; } }, 20, 300));
    } else refuseStartup(from);
    if (silent) install(2);
    else panelInstall(2, 'interactive');
    // Under the same name, a silent update does not touch the registration: it is Windows that does not follow it.
    await check(2, { ...((lost || (silent && from === NEW)) ? {} : { startup: null }), desktop: null });
    console.log(silent ? 'silent' : 'page by page', lost ? 'without the old program' : 'startup turned off', 'OK');
    assert.equal((await h.api('GET','/assets/'+id)).id,id);
    await uninstall(false);
  }
  // Checked at installation, the startup really is on, even after an old refusal. And a file of the user with the name
  // of the old program stays theirs, even after a repair.
  refuseStartup(NEW);
  const foreign = join(app, OLD.file);
  mkdirSync(app);
  writeFileSync(foreign, 'mine', { flag: 'wx' });
  install(2, BOTH);
  assert(!reg(approved, NEW.name));
  install(2);
  assert.equal(readFileSync(foreign, 'utf8'), 'mine');
  unlinkSync(foreign);
  await check(2);
  console.log('foreign file kept');
  await uninstall(true);
  console.log('INSTALLATION OK');
} finally {
  for (const { name } of [NEW, OLD]) if (reg(approved, name)) spawnSync('reg.exe', ['delete', approved, '/v', name, '/f'], options);
  const left = [NEW, OLD].map(({ file }) => join(app, file)).find(file => existsSync(file));
  if (left) {
    spawnSync(left,['quit','--data',data],options);
    const setup = join(app, 'setup');
    const unins = existsSync(setup) && readdirSync(setup).find(f => /^unins\d+\.exe$/i.test(f));
    if (unins) spawnSync(join(setup,unins),['/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART'],options);
  }
  clean();
}
