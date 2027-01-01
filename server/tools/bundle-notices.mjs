// An esbuild input can come from an application's nested dependency.
// Identify its owning package by the last node_modules boundary.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createHash } from 'node:crypto';

const decode = new TextDecoder('utf-8',{fatal:true});
const hash = data => createHash('sha256').update(data).digest('hex');
const own = input => {
  if (input.startsWith('packages/plugin-sdk/')) return 'packages/plugin-sdk';
  if (input.startsWith('app/dist/') || input.startsWith('windows/') || input.startsWith('migrations:')) return;
  const found = input.match(/^((?:.*\/)?node_modules\/(?:@[^/]+\/)?[^/]+)\//);
  if (!found) throw Error('Package not identified: '+input);
  return found[1];
};
export function writeNotices(tree, out, inputs, legal) {
  const dirs = [...new Set(inputs.map(own).filter(Boolean))].sort();
  const texts = ['Immich Windows Edition: licenses and notices of the dependencies bundled into the server'];
  const bundled = [];
  const supplement = name => decode.decode(readFileSync(new URL('./licenses/'+name+'.txt',import.meta.url)));
  const supplied = new Map([
    ['@polka/url@1.0.0-next.29','@polka-url'], ['sirv@3.0.2','sirv'],
    ['nestjs-zod@5.5.0','nestjs-zod'], ['thumbhash@0.1.1','thumbhash'],
  ]);
  for (const dir of dirs) {
    const absolute = join(tree, dir);
    const manifest = readFileSync(join(absolute, 'package.json'));
    const pkg = JSON.parse(manifest);
    const {name,version,license,repository} = pkg;
    if (!name || !version) throw Error('Incomplete package information: '+dir);
    const files = readdirSync(absolute, {withFileTypes:true}).filter(x=>x.isFile())
      .map(x=>x.name).filter(x=>/^(?:(?:un)?licen[cs]e|notice|copyright|copying|third[-_]?party)(?:[._ -].*)?$/i.test(x)).sort();
    const notices = files.map(file=>file+'\n'+decode.decode(readFileSync(join(absolute,file))));
    if (!files.some(f => /^(?:(?:un)?licen[cs]e|copying)/i.test(f))) {
      const key = name+'@'+version;
      const text = file => decode.decode(readFileSync(join(absolute,file)));
      const readme = readdirSync(absolute).find(x => /^readme\.md$/i.test(x));
      const body = readme && text(readme);
      const mark = body && body.search(/^.*Copyright \(c\)/mi);
      if (supplied.has(key)) notices.push(supplement(supplied.get(key)));
      else if (name==='@immich/plugin-sdk') notices.push(decode.decode(readFileSync(join(tree,'LICENSE'))));
      else if (key==='postgres@3.4.9' && license==='Unlicense') {
        notices.push(decode.decode(readFileSync(join(tree,'node_modules/postgres/UNLICENSE'))));
      } else if (license === 'MIT' && body && mark >= 0 && body.slice(mark).includes('Permission is hereby granted')) {
        notices.push(readme+'\n'+body.slice(mark).replaceAll('&lt;', '<').replaceAll('&gt;', '>'));
      } else if (key==='@oazapfts/runtime@1.2.0' && license==='MIT') {
        notices.push('MIT declared by package.json. No copyright notice in the published archive. Standard text:\n'+supplement('MIT'));
      } else if (key==='truncate-utf8-bytes@1.0.2' && license==='WTFPL') {
        notices.push('WTFPL declared by package.json. AUTHORS:\n'+text('AUTHORS')+'\n'+supplement('WTFPL'));
      } else throw Error('Missing licence text for '+key);
    }
    texts.push('=== '+name+' '+version+' ===\n'+notices.join('\n\n'));
    bundled.push({name,version,license,repository:repository?.url??repository,sha256:hash(manifest)});
  }
  texts.push(...new Set(legal));
  writeFileSync(join(out,'THIRD-PARTY-NOTICES.txt'), texts.join('\n\n')+'\n');
  writeFileSync(join(out,'bundled-packages.json'),JSON.stringify(bundled,null,2)+'\n');
  console.log('Packages with notices:',bundled.length);
}
