// Chargeur Windows de @immich/native-core.
import { createRequire } from 'node:module';
import { delimiter } from 'node:path';
import { fileURLToPath } from 'node:url';

// libvips charge ses greffons (HEIC, AVIF, JPEG XL) à part :
// - Node ouvre ce module par un chemin « \\?\C:\… », où les « / » que libvips ajoute ne sont pas reconnus. On lui
//   donne donc sa racine ;
// - les DLL dont dépendent les greffons ne sont cherchées que dans le PATH.
const home = fileURLToPath(new URL('.', import.meta.url)).replace(/\\$/, '');
process.env.VIPSHOME = home;
process.env.PATH = `${home}\\bin${delimiter}${process.env.PATH ?? ''}`;

const binding = createRequire(import.meta.url)('./bin/native-core.node');
export const { Bitmap, Effort, Fit, Format, Profile, Step, decodeImage, imageDimensions, version, vipsVersion } = binding;
