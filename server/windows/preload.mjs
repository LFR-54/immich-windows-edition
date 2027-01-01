import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

if (process.platform !== 'win32') throw Error('Immich Windows Edition requires Windows');
process.env.VITRINE_EMBEDDED = '1';
const root = fileURLToPath(new URL('../', import.meta.url));
// Module resolution, including the three Kysely providers, is handled at build
// time. Only original paths for module-relative data are needed at run time.
Object.defineProperty(globalThis, 'vitrineAt', {
  value(name) {
    const filename = join(root, name);
    return { filename, dirname: dirname(filename), url: pathToFileURL(filename).href };
  },
});
