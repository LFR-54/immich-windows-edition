// Input follows Win32 semantics. Immich stores and orders paths with '/'.
import native from 'node:path/win32';

const slash = value => value.replaceAll('\\', '/');
const wrap = fn => (...args) => slash(fn(...args));
export const sep = '/';
export const { delimiter, basename, extname, isAbsolute, matchesGlob, toNamespacedPath, posix } = native;
export const join = wrap(native.join);
export const normalize = wrap(native.normalize);
export const resolve = wrap(native.resolve);
export const relative = wrap(native.relative);
export const dirname = wrap(native.dirname);
export const format = wrap(native.format);
export const parse = value => {
  const parts = native.parse(value);
  return { ...parts, dir: slash(parts.dir), root: slash(parts.root) };
};
export const win32 = { ...native, sep, join, normalize, resolve, relative, dirname, format, parse };
win32.win32 = win32;
export default win32;
