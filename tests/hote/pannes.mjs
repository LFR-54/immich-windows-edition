// Pannes provoquées : chaque processus est tué en plein travail, puis l'hôte lui-même.
// Usage : node pannes.mjs <programme> <dossier de données neuf> <corpus test-assets>
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { Hote, check, finish, kill, since, sleep, until } from './banc.mjs';

const [root, data, corpus] = process.argv.slice(2);
const hote = await Hote.create(root, data, { limits: { cpuPercent: 40 } });
await hote.launch();
await hote.start();
await hote.admin();
await until(() => /Geodata import completed/.test(hote.log('microservices')), 90);

const sources = ['albums/nature/tanners_ridge.jpg', 'albums/nature/prairie_falcon.jpg', 'formats/raw/Panasonic/DMC-GH4/4_3.rw2', 'formats/raw/Nikon/D80/glarus.nef'];
let serial = 0;
const send = async (count) => {
  const ids = [];
  for (let index = 0; index < count; index++) {
    const source = `${corpus}/${sources[index % sources.length]}`;
    const name = `${data}/tmp/${++serial}-${source.split('/').pop()}`;
    writeFileSync(name, Buffer.concat([readFileSync(source), Buffer.from([serial])]));
    ids.push(await hote.upload(name));
  }
  return ids;
};
const find = (text) => hote.tree().find((item) => item.command.includes(text));
const previews = (ids, seconds) => until(async () => (await Promise.all(ids.map((id) => hote.thumbnail(id)))).every(Boolean), seconds, 500);

// Les traitements meurent : l'interface reste ouverte, le travail reprend.
let ids = await send(8);
let victim = find('launch.mjs microservices');
let start = performance.now();
kill(victim.id);
const alive = await hote.api('GET', '/server/ping').then((answer) => answer.res === 'pong');
const back = await until(() => { const now = find('launch.mjs microservices'); return now && now.id !== victim.id; }, 40);
check('traitements tués : interface disponible, reprise automatique', alive && back, since(start));
check('  aucun aperçu perdu', await previews(ids, 90), `${ids.length} médias`);

// L'interface meurt.
victim = find('launch.mjs api');
start = performance.now();
kill(victim.id);
check('interface tuée : reprise automatique', await until(() => hote.api('GET', '/server/ping').catch(() => false), 60), since(start));

// La file des tâches meurt avec du travail en attente.
await hote.ask({ cmd: 'pause' });
await sleep(500);
ids = await send(8);
await sleep(1500);
victim = find('valkey-server.exe');
start = performance.now();
kill(victim.id);
await until(async () => (await hote.status()).phase !== 'running', 15, 50);
await hote.phase('running', 90);
console.log(`       pile relancée après la mort de la file en ${since(start)}`);
await hote.ask({ cmd: 'resume' });
check('file des tâches tuée : tâches en attente conservées', await previews(ids, 90), `${ids.length} médias`);

// La base meurt.
victim = hote.tree().find((item) => item.name === 'postgres.exe' && item.parent === hote.host.pid);
start = performance.now();
kill(victim.id);
await until(async () => (await hote.status()).phase !== 'running', 15, 50);
await hote.phase('running', 90);
check('base de données tuée : pile relancée', await hote.api('GET', '/assets/statistics').then((all) => all.total === serial), since(start));

// L'hôte meurt : rien ne doit lui survivre, puis tout doit revenir.
ids = await send(4);
const before = await hote.api('GET', '/assets/statistics');
const known = hote.tree().map((item) => item.id);
kill(hote.host.pid);
await hote.exited;
const gone = await until(() => known.every((id) => { try { process.kill(id, 0); return false; } catch { return true; } }), 10);
check('hôte tué : aucun processus orphelin', gone, `${known.length} processus`);
start = performance.now();
await hote.launch();
await hote.start();
const after = await hote.api('GET', '/assets/statistics');
check('relance après coupure brutale : médias intacts', before.total === after.total, `${after.total} médias, prête en ${since(start)}`);
check('  derniers aperçus terminés', await previews(ids, 90));
const original = await fetch(`http://127.0.0.1:${hote.port}/api/assets/${ids[0]}/original`, { headers: { authorization: `Bearer ${hote.token}` } });
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
check('  original identique à l\'octet près', hash(Buffer.from(await original.arrayBuffer())) === hash(readFileSync(`${data}/tmp/${serial - 3}-tanners_ridge.jpg`)));
await hote.quit();
finish();