import { execFileSync, spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { until } from './edge.mjs';

export function probe(root, a, path) {
  const { current } = JSON.parse(readFileSync(join(root, 'install.json'), 'utf8'));
  const ffprobe = join(root, 'versions', current, 'ffmpeg', 'ffprobe.exe');
  const data = execFileSync(ffprobe, ['-v', 'error', '-select_streams', 'v:0',
    '-show_entries', 'stream=duration,nb_frames,width,height', '-of', 'json', path],
    { windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  const [v] = JSON.parse(data).streams;
  const seconds = Number(v.duration), frames = Number(v.nb_frames);
  assert(v.width > 0 && v.height > 0 && frames > 0 && a.duration > 0);
  assert(Math.abs(seconds - a.duration / 1000) <= 0.15, 'Duration of the derivative incompatible with the source');
  return { duration: seconds, frames, width: v.width, height: v.height };
}

export async function startSampler(h, python, metrics) {
  const sampler = spawn(python, ['-I', '-B', join(import.meta.dirname, 'measure-conversions.py'), String(h.host.pid)],
    { windowsHide: true, stdio: ['ignore', 'pipe', 'inherit'] });
  let ready = false;
  createInterface({ input: sampler.stdout }).on('line', line => {
    const { asset, ...data } = JSON.parse(line);
    if (asset) metrics.set(asset, data);
    if (data.ready) ready = true;
  });
  await until(() => ready, 15);
  return sampler;
}
