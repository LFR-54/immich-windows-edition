// Durée de chaque étape du démarrage : premier lancement, lancement à chaud, puis fichiers sortis du cache de Windows.
// Usage : node demarrage.mjs <programme> <dossier de données neuf> [secondes tolérées]
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Hote, check, finish, until } from './banc.mjs';

const [root, data, limit = '120'] = process.argv.slice(2);
const { current } = JSON.parse(readFileSync(`${root}/install.json`, 'utf8'));
const version = `${root}/versions/${current}`;

/** Oublie les fichiers du programme, comme après un redémarrage de la machine. */
function forget() {
  const script = fileURLToPath(new URL('froid.py', import.meta.url));
  const folders = ['server', 'v8', 'postgres/bin', 'postgres/lib', 'valkey'].map((part) => `${version}/${part}`);
  const output = execFileSync(`${version}/ml/python/python.exe`, ['-I', '-S', '-B', script, ...folders], { encoding: 'utf8' });
  const { files, evicted, warm, cold } = JSON.parse(output);
  // Les débits sont donnés à titre d'information : ce disque relit aussi vite que la mémoire de Windows.
  check('fichiers sortis du cache', evicted === files, `${evicted} sur ${files}, ${warm} puis ${cold} Mio/s`);
}

const hote = await Hote.create(root, data);
await hote.launch();

async function start(label) {
  const from = performance.now();
  const seconds = () => (performance.now() - from) / 1000;
  const steps = [];
  let node;
  await hote.ask({ cmd: 'start' });
  const ended = await until(async () => {
    const { phase, message } = await hote.status();
    const step = phase === 'starting' ? message : phase;
    if (steps.at(-1)?.step !== step) steps.push({ step, at: seconds() });
    if (phase !== 'running') node = hote.tree().find((item) => item.command.includes('launch.mjs api')) ?? node;
    return phase === 'running' || phase === 'failed';
  }, 600, 250);
  const total = seconds();
  const [api] = node ? hote.family(node.id) : [];
  console.log(`${label} : ${steps.map(({ step, at }) => `${at.toFixed(1)} s ${step}`).join(' | ')}`);
  console.log(`  processeur de l'interface : ${api?.cpu.toFixed(1)} s`);
  check(`${label} en moins de ${limit} s`, ended && steps.at(-1).step === 'running' && total < Number(limit), `${total.toFixed(1)} s`);
}

await start('premier lancement');
await hote.stop();
await start('à chaud');
await hote.stop();
forget();
await start('à froid');
await hote.stop();
await hote.quit();
finish();
