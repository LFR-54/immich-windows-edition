// From an assembled server with --import ./windows/preload.mjs.
// Use a private test directory. Never point recovery at the caller's TEMP directory.
import assert from 'node:assert/strict';
import { videoSamples } from './remote-samples.mjs';
import { mkdtemp, readdir, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const root = await mkdtemp(join(tmpdir(), 'vitrine-test-'));
const scratch = await mkdtemp(join(root, 'tmp-'));
const mount = await mkdtemp(join(root, 'remote-'));
const image = join(mount, 'échantillon.jpg');
process.env.TMP = process.env.TEMP = scratch;
const remote = await import(pathToFileURL(resolve('app/dist/utils/vitrine-remote.mjs')));
try {
  delete process.env.VITRINE_LOCAL_DRIVES;
  assert.equal(remote.isRemote(image), false);
  assert.equal(await remote.remoteInput(image, false, false), undefined);
  process.env.VITRINE_LOCAL_DRIVES = image[0].toUpperCase() === 'C' ? 'A' : 'C';
  assert.equal(remote.isRemote(image), true);
  assert.equal(remote.isRemote(image[0].toLowerCase() + image.slice(1)), true);
  assert.equal(remote.isRemote(process.env.VITRINE_LOCAL_DRIVES + ':/Photos/local.jpg'), false);
  assert.equal(remote.isRemote('relative.jpg'), false);
  const scope = new remote.RemoteCoverage(['R:/Photos', 'R:/Photos/2020', 'R:/PhotosPlus', 'R:/Dossiers']);
  scope.assets([{ originalPath: 'r:/photos/2020/test.jpg' }, { originalPath: 'R:/PhotosPlus/file.jpg' }]);
  scope.files(['R:/PhotosPlus/file.jpg', 'R:/Photos/image.jpg']);
  assert.throws(() => scope.check(), remote.RemoteReadError);
  scope.files(['r:/Photos/2020/autre.jpg']);
  scope.check();

  await videoSamples(remote, mount);
  assert.deepEqual(await readdir(scratch), []);

  // The missing-asset spool is read only after the final root check.
  {
    await using changes = new remote.MissingAssets();
    assert.deepEqual(await Array.fromAsync(changes.batches()), []);
    const items = Array.from({ length: 3000 }, (_, i) => String(i).padStart(36, '0'));
    await changes.append(items);
    await changes.append(['last']);
    assert.deepEqual(await Array.fromAsync(changes.batches()), [items, ['last']]);
  }
  assert.deepEqual(await readdir(scratch), []);
  await assert.rejects(remote.remoteInput(image, false, false), remote.RemoteReadError);
  // This checks byte transport and eviction. Decoding is exercised on the mounted-drive corpus.
  await writeFile(image, Buffer.alloc(512 * 1024, 17));
  const invalid = new Error('Unsupported codec');
  await assert.rejects(remote.decodeInput(image, async () => { throw invalid; }), (error) => error === invalid);
  await assert.rejects(remote.decodeInput(join(mount, 'absent'), async () => { throw invalid; }), remote.RemoteReadError);
  let first;
  {
    await using metadata = await remote.remoteInput(image, false, false);
    first = metadata.path;
    assert.equal((await stat(first)).size, 512 * 1024);
  }
  {
    await using thumbnail = await remote.remoteInput(image, false, true);
    assert.equal(thumbnail.path, first);
  }
  assert.deepEqual(await readdir(scratch), []);
  await writeFile(image, Buffer.alloc(1024 * 1024));
  const sources = await Promise.all(Array.from({ length: 6 }, async (_, i) => {
    const file = join(mount, i + '.heic');
    await writeFile(file, Buffer.alloc(6 * 1024 * 1024));
    return file;
  }));
  for (const file of sources) {
    await using input = await remote.remoteInput(file, false, false);
    assert.ok(input?.path);
  }
  assert.equal((await readdir(scratch)).length, 5);
  await remote.clearRemoteCopies();
  assert.deepEqual(await readdir(scratch), []);
  await writeFile(join(scratch, 'keep.me'), '');
  await writeFile(join(scratch, 'vitrine-c1-01234567-0123-4567-89ab-0123456789ab.heic'), '');
  await remote.recoverRemoteScratch();
  assert.deepEqual(await readdir(scratch), ['keep.me']);
  console.log('Remote OK: drive class, independent roots, spool, read failure, reuse, eviction and recovery');
} finally {
  await remote.clearRemoteCopies();
  await rm(root, { recursive: true, force: true });
}
