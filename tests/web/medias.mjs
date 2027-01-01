// Exercice privé sur copies anonymisées. Voir README.md pour la préparation et la suppression.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { probe, startSampler } from './outils-video.mjs';
import { existsSync, mkdirSync, copyFileSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { Hote, sleep } from '../hote/banc.mjs';
import { edge, until } from './edge.mjs';

const [root, work, corpus, exe = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'] = process.argv.slice(2);
const python = process.env.VITRINE_TEST_PYTHON;
if (!root || !work || !corpus || !python || existsSync(work)) throw Error('Chemins requis et dossier de travail neuf');
const names = ['dng', 'jpg', 'mov', 'mov', 'jpg', 'rw2', 'jpg', 'rw2', 'jpg', 'rw2', 'mov']
  .map((ext, i) => 'asset' + String(i).padStart(2, '0') + '.' + ext);
assert(names.every(file => statSync(join(corpus, file)).isFile()));
mkdirSync(work, { recursive: true });
const folder = resolve(work, 'subst-vitrine');
const h = await Hote.create(root, join(work, 'data'));
const address = 'http://127.0.0.1:' + h.port;
const metrics = new Map(), pages = [], events = [];
let browser, owner, mounted = false, sampler, failed = false;
function log(name, data = {}) {
  const item = { time: Date.now(), name, ...data };
  console.log(JSON.stringify(item));
  events.push(item);
}
const q = JSON.stringify;
const subst = action => execFileSync(python, ['-I', '-B', resolve(import.meta.dirname, '../../server/tools/subst-test.py'), action, folder],
  { windowsHide: true });
const list = async () => (await h.api('POST', '/search/metadata', { size: 100, withExif: true })).assets.items;
async function signIn() {
  await owner.go(address + '/auth/login');
  for (const [type, value] of [['email', h.account.email], ['password', h.account.password]]) {
    const sel = q('input[type=' + type + ']');
    await owner.wait(`!!document.querySelector(${sel})`);
    await owner.evaluate(`(()=>{ const input = document.querySelector(${sel}); input.value = ${q(value)};
      input.dispatchEvent(new Event('input',{bubbles:true}));
      input.dispatchEvent(new Event('change',{bubbles:true})); })()`);
  }
  await owner.click("document.querySelector('button[type=submit]')");
  await owner.wait("!location.pathname.startsWith('/auth/login')");
  for (let i = 0; i < 16 && await owner.evaluate("location.pathname.startsWith('/auth/onboarding')"); i++) {
    await sleep(600);
    await owner.evaluate("document.querySelector('.place-content-end button')?.click()");
  }
  await owner.go(address + '/photos');
  await owner.wait("location.pathname==='/photos'");
}

const uploadButton = `[...document.querySelectorAll('button')].find(b =>
  /upload|t.l.verser|importer/i.test([b.title,b.ariaLabel,b.innerText].join(' ')))`;
async function upload(file) {
  log('Sélection', { file });
  const first = owner.requests.length;
  await owner.click(uploadButton);
  await owner.selectFile(join(corpus, file));
  const result = await until(() => !owner.alive() ? 'closed' : owner.requests.slice(first)
    .find(r => r.method === 'POST' && r.path === '/api/assets' && r.status), 900, 500);
  assert(result.status >= 200 && result.status < 300);
  const a = await until(async () => (await list()).find(a => a.originalFileName === file && !a.libraryId), 30, 500);
  log('Envoi Edge', { file, bytes: statSync(join(corpus, file)).size });
  return a;
}
async function scan(remote) {
  if (remote) {
    mkdirSync(join(folder, 'Photos'), { recursive: true });
    copyFileSync(join(corpus, names[2]), join(folder, 'Photos', names[2]));
    subst('attach');
    mounted = true;
  }
  const path = remote ? 'R:/Photos' : resolve(corpus).replaceAll('\\', '/');
  const user = await h.api('GET', '/users/me');
  const library = await h.api('POST', '/libraries', { name: remote ? 'Distant' : 'Local', ownerId: user.id, importPaths: [path] });
  await h.api('POST', '/libraries/' + library.id + '/scan');
  return until(async () => {
    const rows = (await list()).filter(a => a.originalPath.startsWith(path + '/'));
    return rows.length === (remote ? 1 : names.length) && rows;
  }, 900, 900);
}
async function converted(a, source) {
  const id = a.id, file = a.originalFileName;
  const proof = await until(() => metrics.get(id) && h.log('microservices').includes('Successfully encoded ' + id) && metrics.get(id), 1800, 700);
  const encoded = join(h.data, 'media', 'encoded-video');
  const path = readdirSync(encoded, { recursive:true }).find(p => p.endsWith(id + '.mp4'));
  const bytes = statSync(join(encoded, path)).size;
  assert(bytes > 0 && proof.samples > 1 && proof.groupPercent > 0);
  const item = await h.api('GET', '/assets/' + id);
  log('Conversion', { source, file, bytes, ...probe(root, item, join(encoded, path)), ...proof });
}
async function ready(rows, source) {
  const out = {};
  for (const a of rows) {
    const file = a.originalFileName;
    assert(names.includes(file) && !out[file]);
    await until(async () => (await h.thumbnail(a.id))?.length > 0, 900, 1100);
    out[file] = await h.api('GET', '/assets/' + a.id);
    if (file.endsWith('.mov') && source === 'local') await converted(a, source);
  }
  log('Aperçus prêts', { source, count: Object.keys(out).length });
  return out;
}

function report(tab) {
  const { failures, blocked, consoleErrors, requests } = tab.report();
  // Ne jamais sérialiser le contenu d'une console, un identifiant ou des paramètres de requête.
  const path = p => p?.replace(/[0-9a-f-]{36}/gi, '[id]').replace(/\/share\/.+/, '/share/[clé]').slice(0, 95);
  const challenges = failures.filter(f => f.path === '/api/shared-links/me' && f.status === 401);
  const expected = challenges.length === 1 && requests.some(r => r.path === '/api/shared-links/me' && r.status === 200);
  const passwordError = /^error network Failed to load resource: .*401 \(Unauthorized\)/;
  return { requests: requests.length, blocked, expectedPasswordChallenge:expected,
    failures: failures.map(f => ({ ...f, path: path(f.path), expected:expected && f === challenges[0] })),
    console: consoleErrors.map(error => ({ kind: error.startsWith('warning') ? 'warning' : 'error',
      expected: expected && passwordError.test(error),
      category: ['HLS', 'AbortError', 'load resource', 'MEDIA_ERR', 'NotSupportedError', 'play()'].find(s => error.includes(s)) ?? 'autre' })) };
}
try {
  await h.launch();
  assert(await h.start(400));
  await until(async () => (await h.status()).queues?.ready, 240, 500);
  await h.admin();
  const settings = await h.api('GET', '/system-config');
  assert(settings.ffmpeg.realtime.enabled);
  settings.map.enabled = false;
  settings.reverseGeocoding.enabled = false;
  await h.api('PUT', '/system-config', settings);
  const config = await h.api('GET', '/public/config');
  assert(!config.map.enabled);
  log('Prêt', { mode: settings.ffmpeg.transcode, threads: settings.ffmpeg.threads, resolution: settings.ffmpeg.targetResolution });
  sampler = await startSampler(h, python, metrics);
  browser = await edge(exe, work, { largeFiles: true });
  owner = await browser.tab();
  pages.push(owner);
  await signIn();
  assert(!(await h.api('GET', '/public/config')).map.enabled);
  log('Connecté', { browser: browser.version });
  const uploads = [];
  for (const name of names.filter(n => !n.endsWith('.mov'))) uploads.push(await upload(name));
  for (const name of names.filter(n => n.endsWith('.mov'))) {
    const a = await upload(name);
    uploads.push(a);
    await converted(a, 'envoi');
  }
  const sent = await ready(uploads, 'envoi');
  const local = await ready(await scan(false), 'local');
  const distant = await ready(await scan(true), 'distant');
  const { view } = await import('./visionnage.mjs');
  await view({ h, address, sent, local, distant, owner, pages, work, exe, python, log });
} catch (error) {
  failed = true;
  const frame = String(error.stack).split('\n').filter(line => /(?:medias|visionnage|edge|banc)\.mjs:\d+/.test(line));
  log('Interruption', { kind: error.name, code: error.code, frames: frame.map(s => s.match(/[\w-]+\.mjs:\d+:\d+/)?.[0]),
    http: error.message?.match(/ : (\d{3}) /)?.[1] });
} finally {
  try {
    for (const tab of pages) await tab.close().catch(() => {});
    await browser?.close();
    if (h.host) await h.quit();
  } finally {
    if (sampler?.exitCode === null) sampler.kill();
    if (mounted) subst('detach');
    const network = pages.map(report);
    log('Réseau', { network });
    if (network.some(x => x.blocked.length || x.console.some(c => !c.expected) ||
      x.failures.some(f => !f.expected && !(f.canceled && f.error==='net::ERR_ABORTED' && f.path?.endsWith('/video/playback'))))) failed = true;
    writeFileSync(join(work, 'mesures.json'), JSON.stringify(events, null, 2));
  }
}
process.exitCode = failed ? 1 : 0;
