// Failures on purpose: each process is killed in the middle of its work, then the host itself.
// Usage: node failures.mjs <program> <new data folder> <test-assets corpus>
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { Bench, check, finish, kill, since, sleep, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const bench = await Bench.create(root, data, { limits: { cpuPercent: 40 } });
await bench.launch();
await bench.start();
await bench.admin();
await until(() => /Geodata import completed/.test(bench.log('microservices')), 90);

const sources = ['albums/nature/tanners_ridge.jpg', 'albums/nature/prairie_falcon.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2', 'formats/raw/Nikon/D80/glarus.nef'];
let serial = 0;
const send = async (count) => {
  const ids = [];
  for (let index = 0; index < count; index++) {
    const source = `${corpus}/${sources[index % sources.length]}`;
    const name = `${data}/tmp/${++serial}-${source.split('/').pop()}`;
    writeFileSync(name, Buffer.concat([readFileSync(source), Buffer.from([serial])]));
    ids.push(await bench.upload(name));
  }
  return ids;
};
const find = (text) => bench.tree().find((item) => item.command.includes(text));
const previews = (ids, seconds) => until(async () => (await Promise.all(ids.map((id) => bench.thumbnail(id)))).every(Boolean), seconds, 500);

// The background work dies: the web interface stays open, the work resumes.
let ids = await send(8);
let victim = find('launch.mjs microservices');
let start = performance.now();
kill(victim.id);
const alive = await bench.api('GET', '/server/ping').then((answer) => answer.res === 'pong');
const back = await until(() => { const now = find('launch.mjs microservices'); return now && now.id !== victim.id; }, 40);
check('background work killed: web interface available, automatic restart', alive && back, since(start));
check('  no preview lost', await previews(ids, 90), `${ids.length} media`);

// The web interface dies.
victim = find('launch.mjs api');
start = performance.now();
kill(victim.id);
check('web interface killed: automatic restart', await until(() => bench.api('GET', '/server/ping').catch(() => false), 60), since(start));

// The job queue dies with work waiting.
await bench.ask({ cmd: 'pause' });
await sleep(500);
ids = await send(8);
await sleep(1500);
victim = find('valkey-server.exe');
start = performance.now();
kill(victim.id);
await until(async () => (await bench.status()).phase !== 'running', 15, 50);
await bench.phase('running', 90);
console.log(`       stack restarted after the death of the queue in ${since(start)}`);
await bench.ask({ cmd: 'resume' });
check('job queue killed: waiting jobs kept', await previews(ids, 90), `${ids.length} media`);

// The database dies.
victim = bench.tree().find((item) => item.name === 'postgres.exe' && item.parent === bench.host.pid);
start = performance.now();
kill(victim.id);
await until(async () => (await bench.status()).phase !== 'running', 15, 50);
await bench.phase('running', 90);
check('database killed: stack restarted', await bench.api('GET', '/assets/statistics').then((all) => all.total === serial), since(start));

// The host dies: nothing must outlive it, then everything must come back.
ids = await send(4);
const before = await bench.api('GET', '/assets/statistics');
const known = bench.tree().map((item) => item.id);
kill(bench.host.pid);
await bench.exited;
const gone = await until(() => known.every((id) => { try { process.kill(id, 0); return false; } catch { return true; } }), 10);
check('host killed: no orphan process', gone, `${known.length} processes`);
start = performance.now();
await bench.launch();
await bench.start();
const after = await bench.api('GET', '/assets/statistics');
check('restart after a sudden cut: media intact', before.total === after.total, `${after.total} media, ready in ${since(start)}`);
check('  last previews finished', await previews(ids, 90));
const original = await fetch(`http://127.0.0.1:${bench.port}/api/assets/${ids[0]}/original`, { headers: { authorization: `Bearer ${bench.token}` } });
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
check('  original identical byte for byte', hash(Buffer.from(await original.arrayBuffer())) === hash(readFileSync(`${data}/tmp/${serial - 3}-tanners_ridge.jpg`)));
await bench.quit();
finish();