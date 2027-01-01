import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { Hote, until } from '../tests/hote/banc.mjs';

const [root, data, mode = 'generate'] = process.argv.slice(2);
const { current } = JSON.parse(readFileSync(join(root, 'install.json'), 'utf8'));
const base = join(root, 'versions', current);
const cache = join(base, 'v8');
const inventory = () => readdirSync(cache, { recursive: true, withFileTypes: true })
  .filter(e => e.isFile()).map(e => statSync(join(e.parentPath, e.name)).size);
const before = inventory();
if (mode === 'verify') {
  if (!before.length) throw Error('Cache vide');
  const result = spawnSync(join(base,'node/node.exe'),
    ['--v8-pool-size=2','--max-old-space-size=384','--import','./windows/preload.mjs',
      '--input-type=module','-e',"await import('./app/dist/workers/api.mjs')"], {
    cwd: join(base,'server'), windowsHide: true, timeout: 900000, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
    env: { ...process.env, NODE_COMPILE_CACHE: cache, NODE_COMPILE_CACHE_PORTABLE: '1',
      NODE_COMPILE_CACHE_READONLY: '1', NODE_DEBUG_NATIVE: 'COMPILE_CACHE' },
  });
  const accepted = result.stderr?.match(/was accepted/g)?.length ?? 0;
  const rejected = result.stderr?.match(/was rejected/g)?.length ?? 0;
  console.log({ accepted, rejected });
  if (result.status !== 0 || !accepted) throw result.error ?? Error(result.stderr?.slice(-1000));
}
const app = await Hote.create(root, data, { limits: { cpuPercent: 25, playbackPercent: 25 } });
const start = performance.now();
try {
  await app.launch();
  if (!await app.start(540)) throw Error('Worker absent');
  const port = app.port;
  const ping = await fetch('http://127.0.0.1:' + port + '/api/server/ping');
  if (!ping.ok || (await ping.json()).res !== 'pong') throw Error('Ping');
  if (!await until(async () => (await app.status()).queues?.ready === true, 240)) throw Error('Worker non prêt');
  console.log('HTTP OK, ms',Math.round(performance.now()-start));
  const file = 'immich-windows-edition-sources.zip';
  const notice = join(root, 'licences', file);
  const served = join(base, 'build', 'www', file);
  if (existsSync(notice) || existsSync(served)) {
    const expected = readFileSync(notice);
    if (!expected.equals(readFileSync(served))) throw Error('Archives des sources différentes');
    const response = await fetch('http://127.0.0.1:' + port + '/' + file, {
      redirect: 'error', signal: AbortSignal.timeout(30_000),
    });
    if (response.status !== 200 || !expected.equals(Buffer.from(await response.arrayBuffer()))) {
      throw Error('Le téléchargement public des sources a échoué');
    }
    await app.admin(); // Compte du banc local dans les données temporaires de construction.
    const about = await app.api('GET', '/server/about');
    if (about.thirdPartySourceUrl !== '/' + file) throw Error('Lien absent des informations du serveur');
    console.log('Archive des sources vérifiée sans session et lien présent dans /server/about', expected.length);
  }
  await app.stop(120);
} finally {
  if (app.host && await app.quit() !== 0) throw Error('Arrêt incomplet');
}
const after = inventory();
if (after.length < 100) throw Error('Cache incomplet');
console.log('V8', before.length, '->', after.length, 'fichiers, octets', after.reduce((a,b)=>a+b,0));
