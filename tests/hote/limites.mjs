// Plafond de processeur, pauses et reprise des traitements, mesurés pendant une vraie conversion 4K et des RAW.
// Usage : node limites.mjs <programme> <dossier de données neuf> <corpus test-assets> <vidéo 4K HEVC d'au moins 80 s>
import { readFileSync, writeFileSync } from 'node:fs';
import { cpus } from 'node:os';
import { Hote, check, finish, need, since, sleep, until } from './banc.mjs';

const [root, data, corpus, video] = process.argv.slice(2);
const hote = await Hote.create(root, data, { limits: { cpuPercent: 10 } });
await hote.launch();
let start = performance.now();
await hote.start();
console.log(`pile prête en ${since(start)}`);
await hote.admin();
await until(() => /Geodata import completed/.test(hote.log('microservices')), 90);

/** Temps processeur de tout le groupe des traitements, enfants compris, d'après Windows et non d'après l'hôte. */
const worker = hote.tree().find((item) => item.command.includes('launch.mjs microservices')).id;
const times = () => {
  const asked = performance.now();
  const read = new Map(hote.family(worker).map((item) => [`${item.id} ${item.born}`, item.cpu]));
  // Windows met parfois un quart de seconde à répondre : le relevé date du milieu de cette attente.
  return { read, at: (asked + performance.now()) / 2 };
};
const share = async (seconds) => {
  const first = times();
  let [before, spent] = [first, 0];
  do {
    await sleep(500);
    // Processus par processus : celui qui se ferme emporte son compteur, et une simple somme baisserait d'autant.
    const after = times();
    for (const [key, cpu] of after.read) spent += cpu - (before.read.get(key) ?? 0);
    before = after;
  } while (before.at - first.at < seconds * 1000);
  return (100 * spent) / ((before.at - first.at) / 1000) / cpus().length;
};

// Copies rendues uniques par un octet final, sans effet sur l'image.
const raws = ['Panasonic/DMC-GH4/4_3.rw2', 'Ricoh/GR3/Ricoh_GR3-450.DNG', 'Nikon/D80/glarus.nef', 'Canon/EOS_30D.CR2'];
const ids = [];
for (let index = 0; index < 8; index++) {
  const source = `${corpus}/formats/raw/${raws[index % raws.length]}`;
  const name = `${index}-${source.split('/').pop()}`;
  writeFileSync(`${data}/tmp/${name}`, Buffer.concat([readFileSync(source), Buffer.from([index])]));
  ids.push(await hote.upload(`${data}/tmp/${name}`));
}
ids.push(await hote.upload(video));
const converting = () => hote.tree().find((item) => item.name === 'ffmpeg.exe' && item.command.includes('encoded-video'));
await hote.save({ limits: { cpuPercent: 60 } });
check('conversion 4K lancée par Immich', await until(converting, 90, 500));

const measure = async (percent) => {
  await hote.save({ limits: { cpuPercent: percent } });
  await sleep(1000);
  return share(8);
};
for (const percent of [10, 30, 50]) {
  const measured = await measure(percent);
  check(`plafond de ${percent} % pendant la conversion`, measured > percent * 0.6 && measured < percent * 1.08, `${measured.toFixed(1)} % de la machine`);
}
const components = (await hote.status()).components;
console.log(components.map((item) => `${item.label} ${item.privateMb} Mo`).join(', '));

// À 50 %, la vidéo serait finie avant la quatrième pause.
await hote.save({ limits: { cpuPercent: 30 } });
const { machine } = await hote.status();
const hour = new Date().getHours();
const time = (value) => `${String((value + 24) % 24).padStart(2, '0')}:00`;
for (const [reason, change, back] of [
  ['user', () => hote.ask({ cmd: 'pause' }), () => hote.ask({ cmd: 'resume' })],
  ['memory', () => hote.save({ limits: { minFreeMb: machine.totalMb } }), () => hote.save({ limits: { minFreeMb: 1024 } })],
  ['disk', () => hote.save({ limits: { minDiskMb: 1e9 } }), () => hote.save({ limits: { minDiskMb: 1024 } })],
  ['schedule', () => hote.save({ limits: { window: [time(hour + 2), time(hour + 3)] } }), () => hote.save({ limits: { window: null } })],
]) {
  // Une conversion finie trop tôt ferait passer son absence pour une pause.
  need(`conversion en cours avant la pause « ${reason} »`, Boolean(converting()));
  await change();
  const paused = await until(async () => (await hote.status()).paused === reason, 10);
  await sleep(1500);
  const idle = await share(3);
  await back();
  const resumed = await until(async () => (await hote.status()).paused === null, 10);
  await sleep(500);
  const again = await share(2);
  check(`pause « ${reason} » en pleine conversion, puis reprise`, paused && idle < 0.7 && resumed && again > 5, `${idle.toFixed(2)} % pendant, ${again.toFixed(1)} % après`);
}

await hote.save({ limits: { cpuPercent: 80 } });
start = performance.now();
const done = await until(async () => !converting() && (await Promise.all(ids.map((id) => hote.thumbnail(id)))).every(Boolean), 150, 1000);
check('aperçus et vidéo produits malgré les pauses', done, `${ids.length} fichiers, ${since(start)} après la dernière reprise`);
const refused = await hote.save({ limits: { cpuPercent: 0 } }).catch((error) => error.message);
check('réglage dangereux refusé', typeof refused === 'string', refused);
await hote.quit();
finish();