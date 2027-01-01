// Test-only preload. It wraps live reads and pauses a real traversal at EOF.
// No file, SQL result or operating-system error is substituted here.
import { pathToFileURL } from 'node:url';
import { syncBuiltinESMExports } from 'node:module';
import { appendFileSync, existsSync, writeFileSync } from 'node:fs';
import fs from 'node:fs/promises';
import files from 'node:fs';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const directory = process.env.VITRINE_TEST_REMOTE_DIRECTORY;
const drive = process.env.VITRINE_TEST_REMOTE_DRIVE;
if (!directory || !/^[A-Z]$/.test(drive ?? '') || !existsSync(join(directory, 'scope.txt'))) throw Error('Test directory required');
const video = drive + ':/Photos/video.mp4';
const report = entry => appendFileSync(join(directory, 'observed.jsonl'), JSON.stringify(entry) + '\n');
const observed = raw => {
  if (typeof raw !== 'string') return;
  const path = raw.replaceAll('\\', '/');
  if (path === drive + ':/Photos/sans-apercu.dng' || path === drive + ':/Photos/tronque.jpg') return path.slice(path.lastIndexOf('/') + 1);
};
const stream = files.createReadStream;
files.createReadStream = function (file, ...args) {
  const input = stream.call(this, file, ...args);
  const name = observed(file);
  if (name) input.once('close', () => report({ name, stream: input.bytesRead }));
  return input;
};
globalThis.vitrineInput = (op, file, result) => {
  const name = observed(file);
  if (name) report({ name, op, result });
};
const original = fs.open;
fs.open = async function (file, ...args) {
  const handle = await original.call(this, file, ...args);
  if (typeof file === 'string' && file.replaceAll('\\', '/') === video) {
    const read = handle.read;
    handle.read = async function (...params) {
      const result = await read.apply(this, params);
      report({ read: result.bytesRead, offset: params[3] });
      return result;
    };
  }
  return handle;
};
syncBuiltinESMExports();

globalThis.vitrineObserve = async () => {
  if (!existsSync(join(directory, 'pause'))) return;
  writeFileSync(join(directory, 'end-of-walk'), 'ready');
  const end = Date.now() + 45000;
  while (existsSync(join(directory, 'pause'))) {
    if (Date.now() > end) throw new Error('Remote test gate expired');
    await sleep(50);
  }
  report({ resumed: true });
};
// Load the public entry points only after wrapping the actual I/O. Shared ESM
// chunks give both this probe and the application the same class identities.
const repository = name => import(pathToFileURL(join(process.cwd(),'app/dist/repositories',name+'.repository.mjs')));
const { MediaRepository } = await repository('media');
const { MetadataRepository } = await repository('metadata');
const { StorageRepository } = await repository('storage');
for (const [type, methods] of [
  [MediaRepository, ['getEmbeddedImages', 'getImageMetadata', 'decodeImage']],
  [MetadataRepository, ['readTags']],
]) {
  for (const name of methods) {
    const original = type.prototype[name];
    type.prototype[name] = async function (file, ...args) {
      const value = await original.call(this, file, ...args);
      globalThis.vitrineInput(name, file, name === 'getEmbeddedImages' ?
        value.map(x => [x.tag, x.buffer.length, x.photometricInterpretation]) : undefined);
      return value;
    };
  }
}
const walkForTest = StorageRepository.prototype.walkOrdered;
StorageRepository.prototype.walkOrdered = async function* (options) {
  yield* walkForTest.call(this, options);
  await globalThis.vitrineObserve();
};
