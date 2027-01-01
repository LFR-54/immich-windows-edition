// Run from the assembled server with a NEW PostgreSQL cluster, empty Valkey, private ports and an empty media directory.
// The database is deliberately left in maintenance. This test never asks for a real password.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const env = process.env;
assert.equal(env.VITRINE_TEST_EMPTY_PASSWORD_DB, '1', 'A disposable empty test instance is required.');
assert.equal(env.IMMICH_HOST, '127.0.0.1');
assert.equal(env.DB_HOSTNAME, '127.0.0.1');
assert.equal(env.REDIS_HOSTNAME, '127.0.0.1');
assert(!env.IMMICH_CONFIG_FILE && !existsSync(join(env.IMMICH_MEDIA_LOCATION, 'upload', '.immich')));
assert(/^\d+$/.test(env.IMMICH_PORT));
const sandbox = mkdtempSync(join(tmpdir(), 'password-'));
const email = 'essai@vitrine.localhost';
const secrets = [];
const secret = (length = 32) => {
  const value = randomBytes(length).toString('base64url').slice(0, length);
  secrets.push(value);
  return value;
};
const [initial, kept, loggedOut, reopened, locked, pending, untouched] = Array.from({ length: 7 }, () => secret());
const api = 'http://127.0.0.1:' + env.IMMICH_PORT + '/api';
const children = [];
let server;
function open(extra = {}) {
  const events = [], logs = [];
  const child = spawn(process.execPath, ['--import', './windows/preload.mjs', './windows/launch.mjs', 'api'], {
    env: { ...env, ...extra, IMMICH_HOST: '127.0.0.1' }, windowsHide: true, stdio: 'pipe',
  });
  const result = { child, events, logs, status: null, closed: false };
  children.push(result);
  let buffer = '';
  for (const stream of [child.stdout, child.stderr]) stream.on('data', chunk => logs.push(chunk));
  child.stdout.on('data', chunk => {
    buffer += chunk.toString('utf8');
    for (;;) {
      const index = buffer.indexOf('\n');
      if (index < 0) return;
      const line = buffer.slice(0, index).trim();
      buffer = buffer.slice(index + 1);
      if (line.startsWith('@vitrine ')) events.push(JSON.parse(line.slice(9)));
    }
  });
  child.on('close', code => { result.status = code; result.closed = true; });
  return result;
}
async function waitFor(test, label, timeout = 120000) {
  const end = performance.now() + timeout;
  while (!test()) {
    if (performance.now() > end) throw Error('Timeout ' + label);
    await sleep(50);
  }
}
async function event(kind) {
  const find = () => server.events.findIndex(item => item.event === kind);
  await waitFor(() => find() >= 0 || server.closed, kind);
  if (find() < 0) throw Error('Server exited before ' + kind + ', code ' + server.status);
  const [item] = server.events.splice(find(), 1);
  assert(item.role === 'api');
  return item;
}
async function ready(maintenance = false) {
  assert.equal((await event('ready')).maintenance, maintenance);
}
async function closed(code = 0) {
  await waitFor(() => server.closed, 'stop');
  assert.equal(server.status, code);
}
async function reset(input, expected, stop = false) {
  server.child.stdin.write(JSON.stringify({ op: 'password', ...input }) + '\n' + (stop ? '{"op":"stop"}\n' : ''));
  const item = await event('password');
  if (typeof expected === 'string') {
    assert(Object.keys(item).sort().join() === 'error,event,role', 'Unexpected fields on failure');
    assert(item.error === expected, 'Unexpected failure code, expected ' + expected);
  } else {
    assert(Object.keys(item).sort().join() === 'email,event,login,role', 'Unexpected fields on success');
    assert(item.email === email && item.login === expected, 'Wrong email or login flag');
  }
}
async function request(path, { method = 'GET', body, token, denied = false } = {}) {
  const response = await fetch(api + path, {
    method, redirect: 'error', signal: AbortSignal.timeout(60000),
    headers: { 'content-type': 'application/json', ...(token && { authorization: 'Bearer ' + token }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  assert(denied ? response.status === 401 : response.ok,
    method + ' ' + path + ' HTTP ' + response.status + (denied ? ' instead of 401' : ''));
  return text && !denied ? JSON.parse(text) : null;
}
async function login(password, denied = false) {
  const data = await request('/auth/login', { method: 'POST', body: { email, password }, denied });
  if (denied) return;
  assert(typeof data?.accessToken === 'string');
  return data.accessToken;
}
const me = (token, denied = false) => request('/users/me', { token, denied });
try {
  server = open();
  await reset({ password: untouched }, 'not-ready');
  await ready();
  await reset({ password: untouched }, 'no-admin');
  console.log('OK before ready, no admin');
  await request('/auth/admin-sign-up', { method: 'POST', body: { email, password: initial, name: 'Essai' } });
  const first = await login(initial);
  for (const input of [{}, { password: '' }, { password: secret(7) }, { password: 12345678 }, { password: null }]) {
    await reset({ ...input, disconnect: true }, 'invalid');
    await me(first);
    await login(initial);
  }
  console.log('OK missing, empty, short, numeric and null refused; password and session unchanged');
  await reset({ password: kept, disconnect: false }, true);
  await login(initial, true);
  const second = await login(kept);
  await me(first);
  console.log('OK old password 401, new password accepted, first session kept');
  await reset({ password: loggedOut, disconnect: true }, true);
  await me(first, true);
  await me(second, true);
  await login(kept, true);
  const token = await login(loggedOut);
  console.log('OK both prior sessions 401, new login valid');
  const config = await request('/system-config', { token });
  config.passwordLogin.enabled = false;
  await request('/system-config', { method: 'PUT', body: config, token });
  await login(loggedOut, true);
  await reset({ password: reopened }, true);
  await login(reopened);
  console.log('OK password login off, restored and verified');
  server.child.stdin.end('{"op":"stop"}\n');
  await closed();
  const file = join(sandbox, 'immich.json');
  writeFileSync(file, JSON.stringify({ passwordLogin: { enabled: false } }));
  server = open({ IMMICH_CONFIG_FILE: file.replaceAll('\\', '/') });
  await ready();
  await reset({ password: locked }, false);
  await login(locked, true);
  console.log('OK locked config returns login=false, login refused');
  await reset({ password: pending }, false, true);
  await closed();
  server = open();
  await ready();
  await login(locked, true);
  const session = await login(pending);
  console.log('OK stop waited for pending reset; login after removing config');
  await request('/admin/maintenance', { method: 'POST', body: { action: 'start' }, token: session });
  await closed(7);
  server = open();
  await ready(true);
  await reset({ password: untouched }, 'not-ready');
  console.log('OK maintenance refused');
} finally {
  for (const instance of children) {
    if (!instance.closed) {
      instance.child.stdin.end('{"op":"stop"}\n');
      await waitFor(() => instance.closed, 'cleanup', 35000).catch(() => instance.child.kill());
      await waitFor(() => instance.closed, 'kill', 10000);
    }
    const bytes = Buffer.concat(instance.logs);
    for (const value of secrets) assert(!bytes.includes(value), 'Test secret appeared in process output');
  }
  rmSync(sandbox, { recursive: true, force: true });
  console.log('OK stdout + stderr checked for all generated secrets,', children.length, 'processes');
}
