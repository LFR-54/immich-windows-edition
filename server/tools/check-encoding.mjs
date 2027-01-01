// The patches and the website must be checked before making the Windows package.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { brotliDecompressSync, gunzipSync } from 'node:zlib';

const [type, directory] = process.argv.slice(2);
assert(['patches', 'www'].includes(type), 'check-encoding.mjs patches|www <folder>');
let checked = 0, compressed = 0;
for (const item of readdirSync(directory, { recursive: true, withFileTypes: true })) {
  if (item.isSymbolicLink()) throw Error('Unexpected link ' + item.name);
  if (!item.isFile()) continue;
  const path = join(item.parentPath, item.name);
  const zipped = /\.(?:gz|br)$/.test(path), original = path.replace(/\.(?:gz|br)$/, '');
  if (type === 'patches' ? !item.name.endsWith('.patch') : !/\.(?:m?js|json|html|css|txt|svg|webmanifest|xml|map)$/i.test(original)) continue;
  const bytes = readFileSync(path);
  if (zipped) {
    const unpacked = path.endsWith('.br') ? brotliDecompressSync(bytes) : gunzipSync(bytes);
    if (!unpacked.equals(readFileSync(original))) throw Error('Inconsistent compressed version ' + relative(directory, path));
    compressed++;
    continue;
  }
  const lines = new TextDecoder('utf-8', { fatal: true }).decode(bytes).split('\n');
  for (let i = 0; i < lines.length; i++) {
    // Keep the real translations "Âge" and "VERSÃO". Abnormal sequences stay forbidden.
    const line = type === 'www' ? lines[i].replace(/\bVERSÃO\b|(?<!\p{L})Âge(?!\p{L})/gu, '') : lines[i];
    if (/[\u00c2\u00c3\ufffd]|\u00e2\u20ac/u.test(line)) {
      throw Error(relative(directory, path) + ':' + (i + 1) + ' suspicious encoding, check the UTF-8 text');
    }
  }
  checked++;
}
if (!checked) throw Error('No text to check.');
console.log(type, checked, 'UTF-8 texts checked,', compressed, 'identical compressed copies');
