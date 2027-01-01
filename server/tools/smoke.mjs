// Run from the assembled server directory with --import ./windows/preload.mjs.
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { tmpdir } from 'node:os';
import { pathToFileURL } from 'node:url';
const root = pathToFileURL(process.cwd() + path.sep);
const load = name => import(new URL(name, root));
const requireApp = createRequire(new URL('./app/package.json', root));
assert.equal(path.sep, '\\', 'path escaped the Immich module scope');
assert.equal(requireApp('node:path').sep, '\\');
assert.equal(process.env.VITRINE_EMBEDDED, '1');
const { StorageCore } = await load('./app/dist/cores/storage.core.mjs');
const { StorageRepository } = await load('./app/dist/repositories/storage.repository.mjs');
const { signedTime } = await load('./windows/adapters.mjs');
const { version, vipsVersion } = await load('./node_modules/@immich/native-core/index.js');
const { exiftool } = await load('./windows/adapters.mjs');
assert.equal(signedTime(4294967295000), -1000);
assert.equal(signedTime(0), 0);
assert.equal(signedTime(1700000000000), 1700000000000);
const here = await mkdtemp(path.join(tmpdir(), 'vitrine-'));
try {
  const local = here.replaceAll('\\','/');
  StorageCore.setMediaLocation(here);
  assert.equal(StorageCore.getBaseFolder('upload'), local + '/upload');
  assert.equal(StorageCore.isImmichPath(here.toUpperCase() + '/upload'), true);
  assert.equal(StorageCore.isImmichPath(local + '-other'), false);
  assert.equal(StorageCore.isImmichPath(local + '/upload/../../escape'), false);
  const repo = new StorageRepository({ setContext() {}, warn(text) { throw new Error(text); } });
  await mkdir(path.join(here, 'excluded'));
  await writeFile(path.join(here, 'photo.jpg'), 'walk-only');
  await writeFile(path.join(here, 'excluded', 'other.jpg'), 'walk-only');
  const filter = {pathsToCrawl:[local], exclusionPatterns:['**/excluded/**'], includeHidden:false};
  const matcher = repo.createMatcher(filter);
  assert.equal(matcher.includes(local + '/EXCLUDED/PHOTO.jpg'), false);
  assert.equal(matcher.includes(local + '/photo.jpg'), true);
  const batches = await Array.fromAsync(repo.walkOrdered(filter));
  assert.deepEqual(batches.flatMap(b => b.files), [local + '/photo.jpg']);
  assert.equal(batches[0].modified[0], (await repo.stat(local + '/photo.jpg')).mtime.getTime());
  assert.equal(await repo.realpath(here.toUpperCase()), local);
  console.log('Windows OK', version(), vipsVersion(), 'ExifTool', await exiftool.version());
} finally {
  await exiftool.end();
  await rm(here, {recursive:true, force:true});
}
