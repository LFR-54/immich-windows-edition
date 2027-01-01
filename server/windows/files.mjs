import fs from 'node:fs/promises';
export * from 'node:fs/promises';

// libuv on this Windows build reports a signed 32-bit modification time as unsigned.
// Only adjust the affected interval. Date and milliseconds must agree for library rescans.
export function signedTime(ms) {
  return ms >= 2 ** 31 * 1000 && ms < 2 ** 32 * 1000 ? ms - 2 ** 32 * 1000 : ms;
}

export async function stat(...args) {
  const result = await fs.stat(...args);
  if (typeof result?.mtimeMs === 'number') {
    const ms = signedTime(result.mtimeMs);
    if (ms !== result.mtimeMs) {
      result.mtimeMs = ms;
      result.mtime = new Date(ms);
    }
  }
  return result;
}

export async function realpath(...args) {
  const path = await fs.realpath(...args);
  return typeof path === 'string' ? path.replaceAll('\\', '/') : path;
}
export default { ...fs, stat, realpath };
