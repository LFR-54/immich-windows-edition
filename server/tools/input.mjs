// Hash every build input, including pnpm's hooks and lockfile, before running any code.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, mkdirSync, writeFileSync, lstatSync } from 'node:fs';
import { dirname, join } from 'node:path';

const [source, dest] = process.argv.slice(2);
const digest = createHash('sha256');
function copy(relative) {
  const path = join(source, relative);
  const stat = lstatSync(path);
  if (stat.isSymbolicLink()) throw new Error('Unexpected link ' + relative);
  if (stat.isDirectory()) {
    for (const name of readdirSync(path).sort()) copy(relative + '/' + name);
    return;
  }
  if (!stat.isFile()) throw new Error('Not a file ' + relative);
  const data = readFileSync(path);
  digest.update(relative + '\0' + data.length + '\0').update(data);
  const target = join(dest, relative);
  mkdirSync(dirname(target), {recursive: true});
  writeFileSync(target, data, {flag: 'wx'});
}
for (const path of ['LICENSE','package.json','pnpm-lock.yaml','pnpm-workspace.yaml','.pnpmfile.cjs',
  'packages/sdk','packages/plugin-sdk','packages/plugin-core','native/crates/native_core_node','server','web','i18n']) copy(path);
const hash = digest.digest('hex');
console.log('Immich 4.0.1 SHA-256', hash);
if (hash !== 'b74d1c7b26e1aaed96ca81b513ad072794748938f51ecb3d58aa608072af6c92') throw new Error('Unexpected source tree');
