// Exercise of the stop while geodata_places is being filled. The data must be new.
import assert from 'node:assert/strict';
import { Bench, until } from '../../tests/host/bench.mjs';

const [root, data] = process.argv.slice(2);
const h = await Bench.create(root, data, { limits: { cpuPercent: 25, playbackPercent: 25 } });
const worker = () => h.log('microservices');
const count = (text, pattern) => [...text.matchAll(pattern)].length;
try {
  await h.launch();
  assert(await h.start(180));
  assert(await until(() => /[0-9]+ geodata records imported/.test(worker()), 120, 50), 'No batch imported');
  const before = worker();
  assert(!before.includes('Geodata import completed'));
  const start = performance.now();
  await h.stop();
  const after = worker();
  const seconds = (performance.now() - start) / 1000;
  console.log('Stop during the import', { seconds, before: count(before, /geodata records imported/g),
    after: count(after, /geodata records imported/g) });
  assert(!/Successfully imported .* geodata records|Geodata import completed/.test(after), 'Import completed during the stop');
  assert(!/10054|unexpected EOF|terminating connection/.test(h.log('postgres')), 'Connection interrupted');
  assert(!/arrêt forcé|forcing it|forced after/.test(h.log('app')), 'Forced stop');
  assert(seconds < 20, 'Time limit of the host exceeded');
  assert(await h.start(180));
  assert(await until(async () => (await h.status()).queues?.ready === true, 180, 400), 'Worker unavailable');
  const final = worker();
  assert.equal(count(final, /Starting geodata import/g), 2);
  assert.equal(count(final, /Geodata import completed/g), 1);
  assert(final.includes('Successfully imported 230425 geodata records'));
  await h.stop();
  assert(!/10054|unexpected EOF|terminating connection/.test(h.log('postgres')), 'Connection interrupted');
  console.log('Complete resumption, 230425 places and two clean stops');
} finally {
  if (h.host) await h.quit();
}
