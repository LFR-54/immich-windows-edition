// Windows loader of @immich/native-core.
import { createRequire } from 'node:module';
import { delimiter } from 'node:path';
import { fileURLToPath } from 'node:url';

// libvips loads its plugins (HEIC, AVIF, JPEG XL) separately:
// - Node opens this module through a "\\?\C:\…" path, where the "/" that libvips adds are not recognized. So we
//   give it its root;
// - the DLLs the plugins depend on are only looked for in the PATH.
const home = fileURLToPath(new URL('.', import.meta.url)).replace(/\\$/, '');
process.env.VIPSHOME = home;
process.env.PATH = `${home}\\bin${delimiter}${process.env.PATH ?? ''}`;

const binding = createRequire(import.meta.url)('./bin/native-core.node');
export const { Bitmap, Effort, Fit, Format, Profile, Step, decodeImage, imageDimensions, version, vipsVersion } = binding;
