// node test-publish.mjs <dossier temporaire> <installateur local de test>
import assert from 'node:assert/strict';
import { createHash, createPublicKey, verify } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { createReadStream } from 'node:fs';
import { copyFile, mkdtemp, open, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const [scratch, image] = process.argv.slice(2);
const work = await mkdtemp(join(resolve(scratch), 'Essai édition '));
const key = join(work, 'privée.pem');
const file = 'Immich-Windows-Edition-4.0.1.2-x64.exe';
const source = join(work, file), dest = join(work, 'Mises à jour'), notes = join(work, 'notes.txt');
const run = (...args) => {
  const result = spawnSync(process.execPath, [join(import.meta.dirname, 'publish.mjs'), ...args], {
    env: { ...process.env, IWE_KEY: key }, encoding: 'utf8', windowsHide: true,
  });
  assert.ifError(result.error);
  assert(![result.stdout, result.stderr].some(text => text.includes('PRIVATE KEY')));
  return result;
};
const hash = async (path) => {
  const h = createHash('sha256');
  for await (const chunk of createReadStream(path)) h.update(chunk);
  return h.digest('hex');
};
try {
  const newKey = run('--new-key', key);
  assert.equal(newKey.status, 0, newKey.stderr);
  assert.match(newKey.stdout.trim(), /^[A-Za-z0-9+/]+=*$/);
  const publisher = createPublicKey({ format: 'der', type: 'spki', key: Buffer.from(newKey.stdout.trim(), 'base64') });
  assert.equal(publisher.asymmetricKeyDetails.namedCurve, 'prime256v1');
  const before = await hash(key);
  assert.equal(run('--new-key', key).status, 1);
  assert.equal(await hash(key), before);

  await copyFile(image, source);
  await writeFile(notes, 'Lecture directe améliorée.\r\n');
  const exposed = run(source, work, notes);
  assert.equal(exposed.status, 1);
  assert.match(exposed.stderr, /Clé privée dans le dossier publié/);
  const posted = run(source, dest, notes);
  assert.equal(posted.status, 0, posted.stderr);
  assert.equal(run(source, dest, notes).status, 0);
  assert.deepEqual((await readdir(dest)).sort(), [file, 'latest.json', 'latest.json.sig']);
  const data = await readFile(join(dest, 'latest.json')), sig = await readFile(join(dest, 'latest.json.sig'));
  const check = () => verify('sha256', data, { key: publisher, dsaEncoding: 'ieee-p1363' }, sig);
  assert.equal(sig.length, 64);
  assert(check());
  const release = JSON.parse(data);
  assert.equal(release.version, '4.0.1.2');
  assert.equal(release.notes, 'Lecture directe améliorée.');
  assert.equal(release.file, file);
  assert.equal(release.sha256, await hash(join(dest, file)));
  assert.equal(release.sha256, await hash(source));
  data[12] ^= 1;
  assert(!check());
  data[12] ^= 1;
  sig[0] ^= 1;
  assert(!check());
  const changed = await open(source, 'r+');
  try {
    const { buffer } = await changed.read(Buffer.alloc(1), 0, 1, 0);
    buffer[0] ^= 1;
    await changed.write(buffer, 0, 1, 0);
  } finally { await changed.close(); }
  assert.notEqual(await hash(source), release.sha256);
  assert.equal(run(source, dest, notes).status, 1);
  assert.equal(await hash(join(dest, file)), release.sha256);
  assert.deepEqual(await readFile(join(dest, 'latest.json')), data);
  console.log('ECDSA P-256 SPKI OK | 64 octets P1363 | altérations JSON, signature et EXE refusées | écrasement refusé');
} finally {
  await rm(work, { recursive: true, force: true });
}
