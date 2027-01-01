import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { checkGuide } from './guide.mjs';
import { Hote, NAME, PROGRAM, until } from '../tests/hote/banc.mjs';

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
/** Traces d'un des deux noms, telles que Windows les suivra : programme, démarrage, raccourcis du menu et du bureau. */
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
const h = await Hote.create(app, data, { startup: { startServer: true }, limits: { cpuPercent: 25, playbackPercent: 25 } });
/**
 * Les trois installateurs d'essai, par leur nom exact : un vrai s'en prendrait à l'installation de l'utilisateur. Une version
 * déjà livrée garde le nom qu'elle avait, et l'écriture de son numéro : 4.0.1-1 au lieu de 4.0.1.1.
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
    'Le lanceur doit être démarré après la publication du manifeste.');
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
/** Comme le Gestionnaire des tâches : l'inscription reste, Windows ne la suit plus. */
const refuseStartup = ({ name }) =>
  execFileSync('reg.exe', ['add', approved, '/v', name, '/t', 'REG_BINARY', '/d', REFUSED, '/f'], options);
const isRefused = ({ name }) => spawnSync('reg.exe', ['query', approved, '/v', name], options).stdout.includes(REFUSED);
function panelInstall(n, mode) {
  execFileSync(python, ['-I', '-B', join(import.meta.dirname, 'wizard.py'), mode, installer(n), work, data],
    { ...options, stdio: 'inherit', timeout: 570000 });
  if (mode !== 'refusal') checkLaunch(join(work, 'captures', mode, 'wizard.log'));
  console.log(mode, n, 'langue, options et dossiers repris');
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
  console.log('programme, démarrage et raccourcis au seul nom de', current.name, Object.keys(expected).map(name => 'sans ' + name).join(', '));
}
/** Empreinte de chaque fichier du panneau et du guide. */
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
/** Dépose un fichier en trop dans chaque dossier : l'installation suivante doit rendre exactement ceux du programme assemblé. */
function replacedFiles() {
  const before = contents(app);
  writeFileSync(join(app, 'panel', 'obsolete-pour-essai.dll'), 'essai', { flag: 'wx' });
  writeFileSync(join(app, 'guide', 'ancienne-page-essai.html'), 'essai', { flag: 'wx' });
  return () => {
    const expected = contents(bundle);
    checkGuide(Object.keys(expected).filter(name => name.startsWith('guide')).map(name => name.slice(6).replaceAll('\\', '/')));
    assert.deepEqual(contents(app), expected);
    const changed = Object.keys(expected).filter(name => expected[name] !== before[name]).length;
    console.log('remplacement vérifié', Object.keys(expected).length, 'fichiers conformes, dont', changed, 'nouveaux ou modifiés');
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
  assert(await until(() => !existsSync(app), 90, 300), 'programme résiduel');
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
  // Une réparation ne remet ni le raccourci que l'utilisateur a supprimé, ni le démarrage qu'il a désactivé.
  const verifyRepair = replacedFiles();
  unlinkSync(shortcut.desktop(NEW));
  refuseStartup(NEW);
  install(2);
  await check(2, { desktop: null });
  assert(isRefused(NEW));
  verifyRepair();
  await uninstall(false);
  // Démarrage désactivé et raccourci supprimé sous l'ancien nom : une mise à jour ne les remet pas, qu'elle soit
  // silencieuse ou faite page par page en gardant les cases telles que l'assistant les propose. Et si l'ancien programme
  // a disparu, le reste suit quand même.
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
    // Sous le même nom, une mise à jour silencieuse ne touche pas à l'inscription : c'est Windows qui ne la suit pas.
    await check(2, { ...((lost || (silent && from === NEW)) ? {} : { startup: null }), desktop: null });
    console.log(silent ? 'silencieuse' : 'page par page', lost ? 'sans l\'ancien programme' : 'démarrage désactivé', 'OK');
    assert.equal((await h.api('GET','/assets/'+id)).id,id);
    await uninstall(false);
  }
  // Coché à l'installation, le démarrage l'est vraiment, même après un ancien refus. Et un fichier de l'utilisateur au nom
  // de l'ancien programme reste le sien, même après une réparation.
  refuseStartup(NEW);
  const foreign = join(app, OLD.file);
  mkdirSync(app);
  writeFileSync(foreign, 'à moi', { flag: 'wx' });
  install(2, BOTH);
  assert(!reg(approved, NEW.name));
  install(2);
  assert.equal(readFileSync(foreign, 'utf8'), 'à moi');
  unlinkSync(foreign);
  await check(2);
  console.log('fichier étranger conservé');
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
