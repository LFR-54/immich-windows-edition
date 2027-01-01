// Les correctifs et le site doivent être vérifiés avant de constituer le paquet Windows.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { brotliDecompressSync, gunzipSync } from 'node:zlib';

const [type, directory] = process.argv.slice(2);
assert(['patches', 'www'].includes(type), 'check-encoding.mjs patches|www <dossier>');
let checked = 0, compressed = 0;
for (const item of readdirSync(directory, { recursive: true, withFileTypes: true })) {
  if (item.isSymbolicLink()) throw Error('Lien inattendu ' + item.name);
  if (!item.isFile()) continue;
  const path = join(item.parentPath, item.name);
  const zipped = /\.(?:gz|br)$/.test(path), original = path.replace(/\.(?:gz|br)$/, '');
  if (type === 'patches' ? !item.name.endsWith('.patch') : !/\.(?:m?js|json|html|css|txt|svg|webmanifest|xml|map)$/i.test(original)) continue;
  const bytes = readFileSync(path);
  if (zipped) {
    const unpacked = path.endsWith('.br') ? brotliDecompressSync(bytes) : gunzipSync(bytes);
    if (!unpacked.equals(readFileSync(original))) throw Error('Version comprimée incohérente ' + relative(directory, path));
    compressed++;
    continue;
  }
  const lines = new TextDecoder('utf-8', { fatal: true }).decode(bytes).split('\n');
  for (let i = 0; i < lines.length; i++) {
    // Conserver les vraies traductions « Âge » et « VERSÃO ». Les suites anormales restent interdites.
    const line = type === 'www' ? lines[i].replace(/\bVERSÃO\b|(?<!\p{L})Âge(?!\p{L})/gu, '') : lines[i];
    if (/[\u00c2\u00c3\ufffd]|\u00e2\u20ac/u.test(line)) {
      throw Error(relative(directory, path) + ':' + (i + 1) + ' encodage suspect, vérifier le texte UTF-8');
    }
  }
  checked++;
}
if (!checked) throw Error('Aucun texte à contrôler.');
console.log(type, checked, 'textes UTF-8 contrôlés,', compressed, 'copies comprimées identiques');
