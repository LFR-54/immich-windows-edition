// Run with FFMPEG_PATH pointing to the private binary and TEMP set to a test directory.
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { availableParallelism } from 'node:os';
import { mkdtemp, readFile, readdir, unlink, rmdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { drainConversions, pauseConversions, spawn } from '../windows/children.mjs';

const folder = await mkdtemp(join(tmpdir(), 'vitrine-hls-'));
const events = [];
const write = process.stdout.write;
const children = [];
process.stdout.write = function (data, ...rest) {
  if (typeof data === 'string' && data.startsWith('@vitrine ')) events.push(JSON.parse(data.slice(9)));
  return write.call(this, data, ...rest);
};
function run(output) {
  const child = spawn('ffmpeg', ['-nostdin', '-loglevel', 'error', '-re', '-f', 'lavfi',
    '-i', 'color=size=64x64:rate=5', '-t', '12', '-threads', '1', ...output],
    { cwd: folder, windowsHide: true, stdio: ['ignore', 'ignore', 'inherit'] });
  const done = once(child, 'close');
  children.push({ child, done });
  return child;
}
function sequence(child, expected) {
  assert.deepEqual(events.filter(e => e.pid === child.pid).map(e => e.event), expected);
}
try {
  const frame = spawn('ffmpeg', ['-nostdin', '-v', 'error', '-f', 'lavfi', '-i', 'color=size=64x64',
    '-frames:v', '1', '-c:v', 'png', '-f', 'image2pipe', 'pipe:1'],
    { cwd: folder, windowsHide: true, stdio: ['ignore', 'pipe', 'inherit'] });
  const result = once(frame, 'close');
  children.push({ child: frame, done: result });
  const png = [];
  frame.stdout.on('data', data => png.push(data));
  assert.equal((await result)[0], 0);
  assert.equal(Buffer.concat(png).toString('ascii', 1, 4), 'PNG');
  assert.deepEqual(frame.spawnargs.slice(1,3), ['-filter_threads','1']);
  assert.deepEqual(frame.spawnargs.slice(-3), ['-threads:v','1','pipe:1']);
  assert.deepEqual(frame.spawnargs.slice(frame.spawnargs.indexOf('-i')-2,frame.spawnargs.indexOf('-i')), ['-threads:v','1']);
  const hls = run(['-c:v', 'libx264', '-g', '5', '-f', 'hls', '-hls_time', '1',
    '-hls_flags', 'independent_segments', 'playlist.m3u8']);
  assert.deepEqual(hls.spawnargs.slice(hls.spawnargs.indexOf('-i')-2, hls.spawnargs.indexOf('-i')),
    ['-threads:v', String(Math.max(1, Math.min(4, Math.floor(availableParallelism()/2))))]);
  const batch = run(['-f', 'null', '-']);
  pauseConversions(true);
  pauseConversions(true);
  const late = run(['-f', 'null', '-']);
  sequence(hls, []);
  sequence(batch, ['suspend']);
  sequence(late, ['suspend']);
  batch.kill('SIGSTOP');
  hls.kill('SIGSTOP');
  pauseConversions(false);
  sequence(batch, ['suspend']);
  sequence(hls, ['suspend']);
  sequence(late, ['suspend', 'resume']);
  batch.kill('SIGCONT');
  hls.kill('SIGCONT');
  pauseConversions(false);
  sequence(batch, ['suspend', 'resume']);
  sequence(hls, ['suspend', 'resume']);
  let interrupted = false;
  drainConversions(() => { interrupted = true; });
  await sleep(3500);
  assert(interrupted);
  assert.equal(hls.exitCode, null);
  assert.equal(hls.signalCode, null);
  assert.match(await readFile(join(folder, 'playlist.m3u8'), 'utf8'), /#EXTINF/);
  assert(batch.killed && late.killed && !hls.killed);
  console.log('OK, one pair of events per child, two interrupted conversions and one live HLS stream');
} finally {
  process.stdout.write = write;
  for (const { child, done } of children) {
    if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
    await done;
  }
  assert.equal(dirname(resolve(folder)), resolve(tmpdir()));
  for (const file of await readdir(folder)) await unlink(join(folder, file));
  await rmdir(folder);
}
