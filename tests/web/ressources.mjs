// Exercice destructif limité à une base neuve. Ne jamais donner ici un répertoire personnel.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { createHash } from 'node:crypto';
import { copyFileSync, closeSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, statSync, writeSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { Hote } from '../hote/banc.mjs';
import { until } from './edge.mjs';
import { probe, startSampler } from './outils-video.mjs';

const [root, work, corpus, mode = 'normal', reserve = '390'] = process.argv.slice(2);
const python = process.env.VITRINE_TEST_PYTHON;
assert(python && ['normal', 'pression'].includes(mode) && !existsSync(work));
mkdirSync(work, { recursive:true });
const h = await Hote.create(root, join(work, 'data'));
const metrics = new Map(), videos = ['asset02.mov', 'asset03.mov', 'asset10.mov'];
const encoded = join(h.data, 'media', 'encoded-video');
let sampler, held;
const log = (event, item) => console.log(JSON.stringify({ event, ...item }));
const digest = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const resultPath = a => join(encoded, readdirSync(encoded, { recursive:true }).find(p => p.endsWith(a.id + '.mp4')));
const count = a => h.log('microservices').split('Successfully encoded ' + a.id).length - 1;
async function finished(a, before = 0) {
  await until(() => metrics.has(a.id) && count(a) > before, 2400, 1000);
  const path = resultPath(a);
  const item = await h.api('GET', '/assets/' + a.id);
  const info = probe(root, item, path);
  const measure = metrics.get(a.id);
  assert(measure.samples && measure.groupPercent > 0);
  log('Dérivé', { file:a.originalFileName, bytes:statSync(path).size, ...measure, ...info });
  return { path, sha:digest(path), ...info };
}
async function scan(source = corpus, expected = 11) {
  const ownerId = (await h.api('GET', '/users/me')).id;
  const path = resolve(source).replaceAll('\\','/');
  const lib = await h.api('POST', '/libraries', { name:'Essai', ownerId, importPaths:[path] });
  await h.api('POST', '/libraries/' + lib.id + '/scan');
  return until(async () => {
    const { assets } = await h.api('POST', '/search/metadata', { size:100 });
    const scoped = assets.items.filter(a=>a.libraryId === lib.id);
    return scoped.length === expected && scoped;
  }, 900, 1100);
}
async function applyPressure() {
  held = spawn(python, ['-I', '-B', join(import.meta.dirname, 'pression.py'), reserve],
    // Éviter le Job interne de libuv pour pouvoir contrôler le plafond du Job du banc.
    { windowsHide:true, detached:true, stdio:['pipe','pipe','inherit'] });
  await new Promise((ok, fail) => {
    held.stdout.once('data', data => data.toString().trim() === 'ready' ? ok() : fail(Error('Réservation')));
    held.once('exit', () => fail(Error('Réservation refusée')));
    held.once('error', fail);
  });
}
async function release() {
  if (!held || held.exitCode !== null) return;
  await new Promise(done => { held.once('exit', done); held.stdin.end(); });
}
async function pressure() {
  const file = videos[2];
  const own = join(work, 'Photos');
  mkdirSync(own);
  copyFileSync(join(corpus, file), join(own, file));
  // Laisser les tâches de démarrage et le nettoyage du tas se terminer avant la référence.
  await new Promise(done => setTimeout(done, 28_000));
  const [a] = await scan(own, 1);
  const { id } = a;
  const good = await finished(a);
  assert.equal(good.frames, 312);
  const jobs = status => h.api('GET', '/queues/videoConversion/jobs?status=' + status);
  const encode = () => h.api('POST','/assets/jobs',{assetIds:[id],name:'transcode-video'});
  const before = count(a);
  // L'observateur alloue des tampons par relevé. Éviter qu'il perturbe les échecs provoqués.
  sampler.kill();
  await applyPressure();
  try {
    await encode();
    const seen = new Set();
    const untilTime = Date.now() + 1200_000;
    while (true) {
      assert(Date.now() < untilTime, 'Échec absent de la file');
      assert.equal(count(a), before, 'Succès indûment signalé sous pression');
      if ((await jobs('failed')).some(j=>j.data.id === id)) break;
      const retries = h.log('microservices').split('Media resource unavailable, retrying in 2 minutes').length - 1;
      if (retries && !seen.has(retries) && (await jobs('delayed')).some(j=>j.data.id === id)) {
        seen.add(retries);
        log('Reprise différée', { retries, preserved:digest(good.path) === good.sha });
      }
      await new Promise(done => setTimeout(done, 1800));
    }
    assert.equal(seen.size, 2);
    assert.equal(digest(good.path), good.sha);
    assert.equal(probe(root, await h.api('GET','/assets/' + id), good.path).frames, 312);
    assert(!existsSync(good.path + '.partiel'));
    log('Échec dans la file', { attempts:3, preserved:true });
  } finally { await release(); }
  metrics.delete(id);
  sampler = await startSampler(h, python, metrics);
  await encode();
  const recovered = await finished(a, before);
  assert.equal(recovered.frames, 312);
  log('Reconversion', { equal:digest(good.path) === good.sha });
}
// Une vraie plage HTTP conserve l'ancienne version ouverte. Bloquer aussi FILE_SHARE_DELETE
// à partir de la création du voisin, jusqu'à trois secondes après la sortie de FFmpeg.
async function whileReading(asset) {
  const { id } = asset;
  const file = resultPath(asset);
  const old = statSync(file, { bigint:true }).ino, sha = digest(file);
  const before = count(asset);
  const client = spawn(python, ['-I', '-B', join(import.meta.dirname, 'plage.py')],
    { windowsHide:true, stdio:['pipe','pipe','inherit'] });
  const reader = createInterface({ input:client.stdout })[Symbol.asyncIterator]();
  const next = async (command) => {
    client.stdin.write(command + '\n');
    const line = await reader.next();
    assert(!line.done, 'Fin prématurée du lecteur HTTP');
    return line.value;
  };
  try {
    const original = JSON.parse(await next(JSON.stringify({ file, id, port:h.port, token:h.token })));
    assert(original.etag && original.size === statSync(file).size);
    const settings = await h.api('GET', '/system-config');
    settings.ffmpeg.targetResolution = settings.ffmpeg.targetResolution === '720' ? '480' : '720';
    await h.api('PUT', '/system-config', settings);
    const retries = () => h.log('microservices').split('Media resource unavailable, retrying in 2 minutes').length - 1;
    const attempts = retries();
    metrics.delete(id);
    await h.api('POST','/assets/jobs',{assetIds:[id],name:'transcode-video'});
    await until(() => existsSync(file + '.partiel'), 180, 90);
    assert(await next('bloquer') === 'held');
    await until(() => metrics.has(id), 600, 150);
    const start = performance.now();
    assert(await next('attendre') === 'free');
    assert(performance.now()-start >= 2950);
    await until(() => count(asset) > before || retries() > attempts, 20, 150);
    assert.equal(retries(), attempts);
    const recovered = await finished(asset, before);
    const publishMs = Math.round(performance.now()-start);
    assert.notEqual(statSync(file, { bigint:true }).ino, old);
    assert(!existsSync(file + '.partiel'));
    assert(!existsSync(file + '.ancien'));
    assert.notEqual(sha, recovered.sha);
    assert.notEqual(original.size, statSync(file).size);
    const headers = { authorization:'Bearer ' + h.token, range:'bytes=2048-65535', 'if-range':original.etag };
    const response = await fetch('http://127.0.0.1:' + h.port + '/api/assets/' + id + '/video/playback', { headers });
    assert.equal(response.status, 200);
    assert(response.headers.get('etag') && response.headers.get('etag') !== original.etag);
    assert.equal(Number(response.headers.get('content-length')), statSync(file).size);
    const hash = createHash('sha256');
    for await (const chunk of response.body) hash.update(chunk);
    assert.equal(hash.digest('hex'), recovered.sha);
    assert.equal(await next('lire'), sha);
    log('Lecture pendant reconversion', { http:206, ifRange:response.status, preserved:true,
      previous:original.size, current:statSync(file).size, frames:recovered.frames, publishMs });
  } finally {
    client.stdin.end();
    if (client.exitCode === null) client.kill();
  }
}

async function damaged() {
  const name = 'abime.mov', path = join(work, name);
  copyFileSync(join(corpus, videos[0]), path);
  const fd = openSync(path, 'r+');
  try {
    const size = 768 * 1024;
    assert.equal(writeSync(fd, Buffer.alloc(size, 0x7f), 0, size, Math.floor(statSync(path).size/2)), size);
  } finally { closeSync(fd); }
  const id = await h.upload(path);
  const result = await finished({ id, originalFileName:name });
  assert(result.frames >= 300);
}
try {
  await h.launch();
  assert(await h.start(400));
  await until(async () => (await h.status()).queues?.ready, 300, 800);
  await h.admin();
  sampler = await startSampler(h, python, metrics);
  log('Démarrage', { mode });
  if (mode === 'pression') await pressure();
  else {
    const rows = await scan();
    for (const name of videos) await finished(rows.find(a=>a.originalFileName === name));
    for (const a of rows) await until(async () => (await h.thumbnail(a.id))?.length, 400, 1800);
    log('Bibliothèque', { count:rows.length });
    await damaged();
    await whileReading(rows.find(a=>a.originalFileName === videos[1]));
  }
} catch (error) {
  log('Interruption', { kind:error.name, code:error.code, frames:String(error.stack).split('\n')
    .map(line=>line.match(/[\w-]+\.mjs:\d+:\d+/)?.[0]).filter(Boolean) });
  process.exitCode = 1;
} finally {
  await release();
  if (h.host) await h.quit();
  if (sampler?.exitCode === null) sampler.kill();
}
