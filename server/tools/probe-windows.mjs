// Optional integration checks. Arguments are a local test file dated 1969-12-31 23:59:59 UTC and the role.
import { once } from 'node:events';
import assert from 'node:assert/strict';
import { pathToFileURL } from 'node:url';
import { stat } from 'node:fs/promises';
const load = name => import(pathToFileURL(process.cwd() + '/app/dist/repositories/' + name + '.repository.mjs'));
const { StorageRepository } = await load('storage');
const { ProcessRepository } = await load('process');
const storage = new StorageRepository({ setContext() {} });
const file = process.argv[3];
const [original, adapted] = await Promise.all([stat(file), storage.stat(file)]);
console.log('mtime', original.mtimeMs, adapted.mtimeMs, adapted.mtime.toISOString());
assert.equal(adapted.mtimeMs, -1000);
assert.equal(adapted.mtime.getTime(), -1000);
const tools = new ProcessRepository();
const child = tools.spawn('ffmpeg', ['-nostdin', '-v', 'error', '-f', 'lavfi', '-i', 'color=size=64x64',
  '-frames:v', '1', '-threads', '1', '-f', 'null', '-'], { stdio: ['ignore','ignore','inherit'] });
const ended = once(child, 'exit');
await once(child, 'spawn');
assert.ok(child.kill('SIGSTOP'));
assert.ok(child.kill('SIGCONT'));
const [exit] = await ended;
assert.equal(exit, 0);
console.log('ffmpeg exit', exit);
