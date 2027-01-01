// Input is a private production tree, never the source checkout or an installed server.
// The loader keeps Node resolution semantics for native packages and files looked up at run time.
import { createRequire, isBuiltin } from 'node:module';
import { cpSync, readFileSync, readdirSync, writeFileSync, mkdirSync, existsSync, lstatSync, realpathSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { writeNotices } from './bundle-notices.mjs';

const [tree, out, compiled] = process.argv.slice(2).map(p => resolve(p));
if (!tree || !out || existsSync(out)) throw Error('Expected production tree and a new output directory');
if (compiled) {
  // Put only the compiled application and workspace packages into the private
  // production install. pnpm's workspace junctions already point inside it.
  for (const [source, target] of [
    [join(compiled,'LICENSE'),'LICENSE'],
    [join(compiled,'server/package.json'),'app/package.json'],
    [join(compiled,'server/dist'),'app/dist'],
    [join(compiled,'packages/plugin-sdk/dist'),'packages/plugin-sdk/dist'],
    [join(import.meta.dirname,'../windows'),'windows'],
  ]) cpSync(source,join(tree,target),{recursive:true,force:false,errorOnExist:true,
    filter: path => !/(\.map|\.d\.[mc]?ts|\.tsbuildinfo)$/.test(path)});
  // The number and versions of packages that pnpm cannot hoist may change.
  // Never follow a junction out of the installation during this copy.
  const nested = join(tree,'server/node_modules');
  if (existsSync(nested)) cpSync(nested, join(tree,'app/node_modules'), {
    recursive: true, force: false, errorOnExist: true,
    filter(path) {
      const key = relative(nested,path).replaceAll('\\','/');
      if (key === '.bin') return false;
      if (!lstatSync(path).isSymbolicLink()) return true;
      if (['@immich/native-core','@immich/plugin-sdk'].includes(key) &&
          realpathSync(path) === realpathSync(join(tree,'node_modules',key))) return false;
      throw Error('Unexpected dependency link '+path);
    },
  });
}
const require = createRequire(join(tree, 'package.json'));
const esbuild = require(join(tree, 'node_modules/esbuild'));
if (esbuild.version !== '0.28.2') throw Error('Unreviewed esbuild ' + esbuild.version);
const slash = path => path.replaceAll('\\', '/');
const nameOf = file => slash(relative(tree, file));
const load = file => readFileSync(file, 'utf8').replaceAll('\r\n', '\n');
const reviewed = JSON.parse(load(new URL('./bundle-locations.json', import.meta.url)));
const digest = text => createHash('sha256').update(text).digest('hex');
const redirect = new Map([
  ['exiftool-vendored', 'images'], ['path', 'slash-path'], ['fs/promises', 'files'], ['child_process', 'children'],
]);
const redirected = new Map();
const placed = new Set();
const providers = new Map([
  ['app/dist/repositories/database.repository.js', ['immich', 'app/dist/schema/migrations']],
]);
const migrated = new Set();
const tables = new Map();
for (const [id, location] of providers.values()) {
  const names = readdirSync(join(tree, location)).filter(f => f.endsWith('.js')).sort();
  if (!names.length) throw Error('No migrations for ' + id);
  const imports = names.map((f,i) => `import * as m${i} from ${JSON.stringify('./'+location+'/'+f)};`);
  const entries = names.map((f,i) => `${JSON.stringify(f)}:m${i}`);
  tables.set(id, { names, contents: imports.join('\n') + '\nexport default {' + entries.join(',') + '};' });
}

// Keep Kysely's FileMigrationProvider (including default-export handling).
// Virtualize only directory enumeration and loading. One lazy chunk per database.
function migrationProvider(text, name) {
  const [id] = providers.get(name);
  const needle = 'provider: new FileMigrationProvider({';
  const start = text.indexOf(needle), end = text.indexOf('}),', start);
  if (start < 0 || start !== text.lastIndexOf(needle) || end < 0) throw Error('Changed provider ' + name);
  migrated.add(id);
  const key = JSON.stringify('vitrine:' + id);
  return text.slice(0, start) + `provider: new FileMigrationProvider({
    fs:{readdir: async () => Object.keys((await import(${key})).default)},
    path:{join: (_, file) => file}, migrationFolder:'${id}',
    import:async file => (await import(${key})).default[file]
  }),` + text.slice(end+3);
}
const roots = new Set(['@immich/native-core','@immich/walkrs','msgpackr-extract','bcrypt',
  'exiftool-vendored.exe','geo-tz','swagger-ui-dist']);
const optional = new Set(['exiftool-vendored.pl','class-transformer','class-validator','typescript',
  '@fastify/static','@nestjs/microservices','@valkey/valkey-glide','pg-native','bufferutil','utf-8-validate']);
// The application only uses plain-text and non-prettified HTML renderers.
// The offline runtime has no Fig shell-completion generator (its other Prettier client).
const packageName = specifier => /^(@[^/]+\/[^/]+|[^./@][^/]*)/.exec(specifier)?.[1];
const resolution = {
  name: 'vitrine',
  setup(build) {
    build.onResolve({filter: /^vitrine:/}, ({ path }) => ({ path: path.slice(8), namespace: 'migrations' }));
    build.onLoad({filter: /.*/, namespace: 'migrations'}, ({ path }) => ({
      contents: tables.get(path).contents, resolveDir: tree, loader: 'js',
    }));
    build.onResolve({filter: /.*/}, args => {
      if (args.kind === 'entry-point') return;
      const parent = nameOf(args.importer);
      const name = args.path.replace(/^node:/,'');
      const fluent = parent.endsWith('node_modules/fluent-ffmpeg/lib/processor.js');
      if (redirect.has(name) && (parent.startsWith('app/dist/') || (fluent && name === 'child_process'))) {
        const key = fluent ? 'fluent-ffmpeg' : name;
        redirected.set(key, (redirected.get(key) ?? 0) + 1);
        return {path: join(tree, 'windows', redirect.get(name)+'.mjs')};
      }
      const pkg = packageName(args.path);
      if ((pkg === 'prettier' && parent === 'node_modules/@react-email/render/dist/node/index.mjs') ||
          (pkg === '@fig/complete-commander' && parent.endsWith('/completion.factory.js'))) {
        return { path: args.path, external: true };
      }
      if (roots.has(pkg) || optional.has(pkg)) return {path: args.path, external: true};
    });
    build.onLoad({filter: /\.[cm]?js$/}, args => {
      const name = nameOf(args.path);
      if (name.startsWith('../') || /^[A-Za-z]:|^\/\//.test(name)) throw Error('Unexpected input outside the tree ' + name);
      let text = load(args.path);
      const before = text;
      if (/\bimport\.meta\b|\b__(?:dirname|filename)\b/.test(text) || providers.has(name)) {
        const hash = digest(text);
        if (reviewed[name] !== hash) throw Error('Review module location or migrations: ' + name + ' ' + hash);
        placed.add(name);
        if (providers.has(name)) text = migrationProvider(text, name);
        if (name === 'app/dist/services/cli.service.js') {
          const line = "await this.storageRepository.readdir(join(import.meta.dirname, '../schema/migrations'))";
          if (!text.includes(line)) throw Error('Changed migration listing');
          text = text.replace(line, JSON.stringify(tables.get('immich').names));
        }
        if (name === 'node_modules/nestjs-zod/dist/index.mjs') {
          text = "import * as vitrineSwagger from '@nestjs/swagger';\n" +
            text.replace('__require("@nestjs/swagger").ApiResponse', 'vitrineSwagger.ApiResponse');
        }
        const at = `globalThis.vitrineAt(${JSON.stringify(name)})`;
        text = text.replace(/\bimport\.meta\.(url|dirname|filename)\b/g, (_, key) => `(${at}.${key})`)
          .replace(/(?<![\w$.'"])__(dirname|filename)\b(?!\s*=)/g, (_, key) => `(${at}.${key})`);
      }
      if (text !== before) return { contents: text, loader: 'js', resolveDir: dirname(args.path) };
    });
  },
};
// Keep stable entry points for the host, the probe, the version warmer and the
// post-build diagnostics. They all import the same implementations as the workers.
const entries = Object.fromEntries([
  ...['launch','probe','password','requeue','adapters'].map(n => ['windows/'+n, 'windows/'+n+'.mjs']),
  ...['workers/api','workers/microservices','workers/maintenance','cores/storage.core',
    'repositories/storage.repository','repositories/process.repository','repositories/media.repository',
    'repositories/metadata.repository','repositories/email.repository','repositories/oauth.repository','repositories/plugin.repository',
    'repositories/telemetry.repository','repositories/database.repository','maintenance/maintenance-health.repository',
    'utils/vitrine-mp4','utils/vitrine-remote'].map(n => ['app/dist/'+n,'app/dist/'+n+'.js']),
  ['app/swagger','node_modules/@nestjs/swagger/dist/swagger-ui/swagger-ui.js'],
]);
const product = await esbuild.build({
  absWorkingDir: tree, entryPoints: entries, outdir: out, bundle: true, splitting: true, format: 'esm',
  platform: 'node', target: 'node26', keepNames: true, metafile: true, write: false, logLevel:'silent',
  plugins: [resolution], chunkNames:'chunks/[name]-[hash]', legalComments:'external', outExtension:{'.js':'.mjs'},
  banner: { js: "import { createRequire as vitrineRequire } from 'node:module'; const require = vitrineRequire(import.meta.url);" },
}).catch(error => {
  for (const e of error.errors ?? []) console.error(e.location?.file, e.text);
  throw Error('Server bundle failed');
});
if (product.warnings.length) throw Error(product.warnings.map(x=>x.text).join('\n'));
for (const key of [...redirect.keys(), 'fluent-ffmpeg']) {
  if (!redirected.has(key)) throw Error('Missing redirection: '+key);
}
for (const key of tables.keys()) if (!migrated.has(key)) throw Error('Missing migrations: '+key);
for (const file of Object.values(product.metafile.outputs)) {
  for (const {path, external} of file.imports) {
    if (!external || isBuiltin(path)) continue;
    const pkg = packageName(path);
    if (!roots.has(pkg) && !optional.has(pkg) && pkg !== 'prettier' && pkg !== '@fig/complete-commander') throw Error('Unresolved import: '+path);
  }
}
mkdirSync(out, {recursive:true});
for (const file of product.outputFiles) {
  if (file.path.endsWith('.LEGAL.txt')) continue;
  mkdirSync(dirname(file.path), {recursive:true});
  writeFileSync(file.path, file.contents, {flag:'wx'});
}
const inputs = Object.keys(product.metafile.inputs);
if (inputs.some(x => /(?:^|\/)node_modules\/(?:prettier|esbuild|@esbuild)\//.test(x))) throw Error('Build-only dependency in server');
if (inputs.some(x => /@futo-org/.test(x))) throw Error('FUTO Backups is not redistributable');
const legal = product.outputFiles.filter(x=>x.path.endsWith('.LEGAL.txt')).map(x=>x.text).filter(Boolean);
writeFileSync(join(out,'external.json'), JSON.stringify([...roots].sort()));
writeNotices(tree, out, inputs, legal);
console.log('Workers:', inputs.length, 'inputs,', readdirSync(join(out,'chunks')).length, 'shared chunks');
console.log('Origins:',placed.size,'redirections:',Object.fromEntries(redirected));
console.log('Kysely migrations:',Object.fromEntries([...tables].map(([id,t])=>[id,t.names.length])));
