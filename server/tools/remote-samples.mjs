// Real files and reads. Synthetic ISO BMFF tables let us check offsets and
// budgets without distributing a user's camera footage or creating a two-hour clip.
import assert from 'node:assert/strict';
import { readFile, truncate, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const MiB = 1024 * 1024;
const words = (...values) => {
  const data = Buffer.alloc(values.length * 4);
  values.forEach((value, i) => data.writeUInt32BE(value, i * 4));
  return data;
};
const box = (name, ...children) => {
  const body = Buffer.concat(children);
  return Buffer.concat([words(8 + body.length), Buffer.from(name), body]);
};

function movie(start, size, { wide = false, fixed = false, count = 1, pad = 0 } = {}) {
  const offsets = wide ? box('co64', words(0, 1, 0, start)) : box('stco', words(0, 1, start));
  const sizes = box('stsz', fixed ? words(0, size, count) : words(0, 0, count, size));
  const timing = box('stts', words(0, 1, count, 1500));
  const description = box('stsd', words(0, 1, 8), Buffer.from('avc1'));
  const padding = box('free', Buffer.alloc(pad, 0xdb));
  const table = box('stbl', description, sizes, padding, offsets, timing);
  // The handler type of a video track, not a French word.
  const title = box('hdlr', words(0, 0), Buffer.from('vide'));
  const media = box('mdia', title, box('mdhd', words(0, 0, 0, 90000)), box('minf', table));
  return box('moov', box('trak', media), box('udta', box('PANA', Buffer.from('sample'))));
}

export async function videoSamples(remote, mount) {
  const { firstPictureEnd, parseRemoteIndex } = await import(pathToFileURL(resolve('app/dist/utils/windows-mp4.mjs')));
  for (const wide of [false, true]) for (const fixed of [false, true]) {
    const index = movie(1000, 3000000, { wide, fixed }).subarray(8);
    assert.equal(firstPictureEnd(index, 999, 3001000), 3001000);
    assert.throws(() => firstPictureEnd(index, 1001, 3001000), RangeError);
    assert.throws(() => firstPictureEnd(index, 999, 3000999), RangeError);
    assert.throws(() => firstPictureEnd(index.subarray(0, -1), 999, 3001000), RangeError);
  }
  assert.equal(firstPictureEnd(box('mvex'), 0, 10), undefined);

  const first = 3 * MiB;
  const data = box('mdat', Buffer.alloc(first + 16, 0xa2));
  const skip = box('skip', Buffer.alloc(32768, 0xda));
  for (const tail of [false, true]) {
    const path = join(mount, tail ? 'tail.mov' : 'head.mov');
    const config = { wide: true, pad: 10 * MiB };
    const position = (tail ? 0 : movie(0, first, config).length) + skip.length;
    const index = movie(position + 8, first, config);
    await writeFile(path, Buffer.concat(tail ? [skip, data, index] : [index, skip, data]));
    await using copy = await remote.remoteInput(path, true, true);
    const sample = await readFile(copy.path);
    assert.equal(sample.length, skip.length + first + 8 + index.length);
    assert.equal(sample.readUInt32BE(position), first + 8);
    assert.equal(sample.subarray(position + 8, position + 8 + first).equals(data.subarray(8, first + 8)), true);
    assert.ok(sample.includes('PANA'));
    assert.equal(sample[sample.indexOf('free') + 4], 0);
    assert.equal(sample[sample.indexOf('skip') + 4], 0);
    assert.equal(sample.indexOf('moov'), (tail ? position + first + 8 : 0) + 4);
  }

  // A 64-bit mdat and a second gap before the trailing movie index.
  {
    const path = join(mount, 'extended.mov');
    const header = Buffer.concat([words(1), Buffer.from('mdat'), words(0, data.length + 8)]);
    const index = movie(16, first);
    await writeFile(path, Buffer.concat([header, data.subarray(8), skip, index]));
    await using copy = await remote.remoteInput(path, true, true);
    const sample = await readFile(copy.path);
    assert.equal(sample.readBigUInt64BE(8), BigInt(16 + first));
    assert.deepEqual(sample.subarray(16 + first), index);
    assert.ok(sample.subarray(16, 16 + first).equals(data.subarray(8, 8 + first)));
  }

  for (const [name, bytes, reason] of [
    ['short', box('moov', box('trak', words(1), Buffer.from('free')), box('free')), /Truncated extended/],
    ['count', Buffer.concat(Array.from({ length: 513 }, () => box('free'))), /Invalid video box/],
    ['double', Buffer.concat([box('mdat', words(1, 2)), box('mdat', words(3, 4))]), /multiple video data/],
  ]) {
    const path = join(mount, name + '.mov');
    await writeFile(path, bytes);
    await assert.rejects(remote.remoteInput(path, true, true), reason);
  }

  for (const [name, size, position, reason] of [
    ['read', 25 * MiB, 1024, /exceeds budget/],
    ['disk', 1 * MiB, 32 * MiB, /exceeds budget/],
  ]) {
    const path = join(mount, name + '.mov');
    const index = movie(position, size);
    const length = position + size;
    await writeFile(path, Buffer.concat([index, words(length - index.length), Buffer.from('mdat')]));
    await truncate(path, length);
    await assert.rejects(remote.remoteInput(path, true, true), reason);
  }

  const count = 432000;
  const track = { frameCount: count, index: 0, timeBase: 90000, timeBaseNum: 1 };
  const parse = (n) => parseRemoteIndex(movie(500, 1000, { count: n, fixed: true }), { ...track, frameCount: n },
    () => assert.fail('CFR has no sorting step'));
  const result = parse(count);
  assert.equal(result.outputFrames, count);
  assert.equal(result.keyframePts.length, count);
  assert.equal(result.keyframePts.at(-1), (count - 1) * 1500);
  assert.equal(result.totalDuration, 7200 * track.timeBase);
  assert.equal(parse(count + 1), null);
  console.log('MP4 OK: stco/co64, head/tail moov, padding, read and disk budgets, 432000 intra frames');
}
