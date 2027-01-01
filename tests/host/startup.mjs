// Duration of each step of the start: first start, warm start, then with the files evicted from the Windows cache.
// Usage: node startup.mjs <program> <new data folder> [seconds allowed]
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Bench, check, finish, until } from './bench.mjs';

const [root, data, limit = '120'] = process.argv.slice(2);
const { current } = JSON.parse(readFileSync(`${root}/install.json`, 'utf8'));
const version = `${root}/versions/${current}`;

/** Forgets the files of the program, as after a restart of the computer. */
function forget() {
  const script = fileURLToPath(new URL('cold.py', import.meta.url));
  const folders = ['server', 'v8', 'postgres/bin', 'postgres/lib', 'valkey'].map((part) => `${version}/${part}`);
  const output = execFileSync(`${version}/ml/python/python.exe`, ['-I', '-S', '-B', script, ...folders], { encoding: 'utf8' });
  const { files, evicted, warm, cold } = JSON.parse(output);
  // Throughputs are given for information: this drive reads as fast as the memory of Windows.
  check('files evicted from the cache', evicted === files, `${evicted} of ${files}, ${warm} then ${cold} MiB/s`);
}

const bench = await Bench.create(root, data);
await bench.launch();

async function start(label) {
  const from = performance.now();
  const seconds = () => (performance.now() - from) / 1000;
  const steps = [];
  let node;
  await bench.ask({ cmd: 'start' });
  const ended = await until(async () => {
    const { phase, message } = await bench.status();
    const step = phase === 'starting' ? message : phase;
    if (steps.at(-1)?.step !== step) steps.push({ step, at: seconds() });
    if (phase !== 'running') node = bench.tree().find((item) => item.command.includes('launch.mjs api')) ?? node;
    return phase === 'running' || phase === 'failed';
  }, 600, 250);
  const total = seconds();
  const [api] = node ? bench.family(node.id) : [];
  console.log(`${label} : ${steps.map(({ step, at }) => `${at.toFixed(1)} s ${step}`).join(' | ')}`);
  console.log(`  processor time of the web interface: ${api?.cpu.toFixed(1)} s`);
  check(`${label} in less than ${limit} s`, ended && steps.at(-1).step === 'running' && total < Number(limit), `${total.toFixed(1)} s`);
}

await start('premier lancement');
await bench.stop();
await start('warm');
await bench.stop();
forget();
await start('cold');
await bench.stop();
await bench.quit();
finish();
