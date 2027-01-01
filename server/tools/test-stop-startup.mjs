// Exercice de l'arrêt pendant le remplissage de geodata_places. Les données doivent être neuves.
import assert from 'node:assert/strict';
import { Vitrine, until } from '../../tests/hote/banc.mjs';

const [root, data] = process.argv.slice(2);
const h = await Vitrine.create(root, data, { limits: { cpuPercent: 25, playbackPercent: 25 } });
const worker = () => h.log('microservices');
const count = (text, pattern) => [...text.matchAll(pattern)].length;
try {
  await h.launch();
  assert(await h.start(180));
  assert(await until(() => /[0-9]+ geodata records imported/.test(worker()), 120, 50), 'Aucun lot importé');
  const before = worker();
  assert(!before.includes('Geodata import completed'));
  const start = performance.now();
  await h.stop();
  const after = worker();
  const seconds = (performance.now() - start) / 1000;
  console.log('Arrêt pendant import', { seconds, before: count(before, /geodata records imported/g),
    after: count(after, /geodata records imported/g) });
  assert(!/Successfully imported .* geodata records|Geodata import completed/.test(after), 'Import achevé pendant l’arrêt');
  assert(!/10054|unexpected EOF|terminating connection/.test(h.log('postgres')), 'Connexion interrompue');
  assert(!/arrêt forcé/.test(h.log('vitrine')), 'Arrêt forcé');
  assert(seconds < 20, 'Délai de l’hôte dépassé');
  assert(await h.start(180));
  assert(await until(async () => (await h.status()).queues?.ready === true, 180, 400), 'Worker indisponible');
  const final = worker();
  assert.equal(count(final, /Starting geodata import/g), 2);
  assert.equal(count(final, /Geodata import completed/g), 1);
  assert(final.includes('Successfully imported 230425 geodata records'));
  await h.stop();
  assert(!/10054|unexpected EOF|terminating connection/.test(h.log('postgres')), 'Connexion interrompue');
  console.log('Reprise complète, 230425 lieux et deux arrêts propres');
} finally {
  if (h.host) await h.quit();
}
