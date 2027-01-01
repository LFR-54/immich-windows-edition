// Compare the local sample parser with Immich's full ffprobe packet scan.
// Supply only disposable, local test videos. The reference reads every packet.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [bundle, ...files] = process.argv.slice(2);
assert(files.length > 0, 'Expected server root, then local test videos');
await import(pathToFileURL(resolve(bundle, 'windows/preload.mjs')).href);
const load = name => import(pathToFileURL(join(resolve(bundle), 'app/dist', name + '.mjs')).href);
const { MediaRepository } = await load('repositories/media.repository');
const { remoteInput } = await load('utils/vitrine-remote');
const { parseRemoteIndex } = await load('utils/vitrine-mp4');
const repo = new MediaRepository({ setContext() {} });
for (const name of files) {
  const local = resolve(name);
  process.env.VITRINE_LOCAL_DRIVES = local[0].toUpperCase() === 'C' ? 'A' : 'C';
  await using copy = await remoteInput(local, true, true);
  const buffer = await readFile(copy.path);
  const { videoStreams: [video] } = await repo.probe(copy.path);
  const derived = await repo.probeRemotePackets(copy.path, video);
  const reference = await repo.probePackets(local, video.index);
  assert(reference && derived, 'Expected an indexed test video');
  // ffprobe can find additional sync points by parsing bitstream contents.
  // Never claim a key that is absent from the reference, nor a different clock.
  for (const field of ['packetCount', 'totalDuration', 'outputFrames']) {
    assert.equal(derived[field], reference[field], name + ' ' + field);
  }
  let position = 0;
  for (let k = 0; k < derived.keyframePts.length; k++) {
    const i = reference.keyframePts.indexOf(derived.keyframePts[k], position);
    assert(i >= 0);
    assert.equal(derived.keyframeAccDuration[k], reference.keyframeAccDuration[i]);
    assert.equal(derived.keyframeOwnDuration[k], reference.keyframeOwnDuration[i]);
    position = i + 1;
  }
  const exact = derived.keyframePts.length === reference.keyframePts.length;
  if (exact) assert.deepEqual(derived, reference);
  console.log(exact ? 'Exact' : 'Subset of ' + reference.keyframePts.length + ' ffprobe keyframes');
  console.log(name, 'sample', buffer.length, 'frames', derived.packetCount, 'ticks', derived.totalDuration,
    'output', derived.outputFrames, 'keys', derived.keyframePts.length);
  const invalid = (bytes, stream = video) => assert.equal(parseRemoteIndex(bytes, stream, () => assert.fail()), null);
  invalid(buffer.subarray(0, buffer.length - 1));
  invalid(buffer, { ...video, index: 50000 });
  invalid(buffer, { ...video, frameCount: 0xffff_ffff });
  const tampered = Buffer.from(buffer);
  for (let at = tampered.indexOf('stts'); at > 0; at = tampered.indexOf('stts', at + 4)) {
    tampered.writeUInt32BE(0xffff_ffff, at + 12);
  }
  invalid(tampered);
  console.log('Rejected truncated input, unknown track, excessive frame and timing counts');
}
