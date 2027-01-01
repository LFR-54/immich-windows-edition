// Copy beside upstream test/vitest.config.mjs. Vitest transpiles TypeScript internally,
// bypassing Node's ESM hooks. Apply the runtime path adapter only to Immich modules.
import upstream from './vitest.config.mjs';
import { dirname, relative, resolve } from 'node:path';

const src = resolve(upstream.test.root, 'src').replaceAll('\\','/') + '/';
const paths = resolve(upstream.test.root, 'test/slash-path.mjs');
export default {
  ...upstream,
  plugins: [{
    name: 'vitrine-immich-path',
    enforce: 'pre',
    transform(code, id) {
      if (!id.replaceAll('\\','/').startsWith(src) || id.endsWith('.spec.ts')) return;
      const adapter = relative(dirname(id), paths).replaceAll('\\','/');
      return code.replace(/from (['"])(?:node:)?path\1/g, "from '" + adapter + "'");
    },
  }, ...upstream.plugins],
};
