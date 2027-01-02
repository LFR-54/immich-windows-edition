// Shared tools of the tests: a real stack, in a new folder, driven through its command pipe.
import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, openAsBlob, readFileSync, readdirSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { createServer, connect } from 'node:net';
import { basename, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';

export { sleep };

export const NAME = 'Immich Windows Edition';
/** Program of the host and, in its "panel" folder, that of the panel. */
export const PROGRAM = 'ImmichWindowsEdition.exe';
export const PANEL = 'ImmichWindowsEditionPanel.exe';

let failures = 0;
export const check = (label, ok, detail = '') => {
  if (!ok) failures++;
  console.log(`${ok ? 'OK    ' : 'FAILED'} ${label}${detail === '' ? '' : `: ${detail}`}`);
  return ok;
};
/** Prerequisite without which the rest would prove nothing: the test stops there. */
export const need = (label, ok, detail) => {
  if (!check(label, ok, detail)) throw new Error(`test stopped: "${label}" is missing`);
};
export const finish = () => {
  console.log(failures ? `${failures} FAILED` : 'ALL GOOD');
  process.exitCode = failures ? 1 : 0;
};
export const since = (start) => `${((performance.now() - start) / 1000).toFixed(1)} s`;

export async function until(condition, seconds, every = 200) {
  const end = performance.now() + seconds * 1000;
  for (;;) {
    const value = await condition();
    if (value) return value;
    if (performance.now() > end) return undefined;
    await sleep(every);
  }
}

export const freePort = () =>
  new Promise((done) => {
    const server = createServer().listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

/** Same calculation as `Layout::instance` in the host. Up to 4.0.1.6, the name was "vitrine". */
function instanceOf(data, name = 'immich-windows-edition') {
  const text = resolve(data).toLowerCase().replaceAll('/', '\\').replace(/\\+$/, '');
  let hash = 0xcbf29ce484222325n;
  for (const byte of Buffer.from(text)) hash = ((hash ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
  return `${name}-${hash.toString(16).padStart(16, '0')}`;
}

export const kill = (pid) => process.kill(pid, 'SIGKILL');

/**
 * Test program whose Immich launcher is replaced; everything else points to the original.
 * `launcher` receives a way to name an original file, and the text of the real launcher.
 */
export function withLauncher(source, root, launcher) {
  const { current } = JSON.parse(readFileSync(`${source}/install.json`, 'utf8'));
  const [from, version] = [source, root].map((folder) => `${folder}/versions/${current}`);
  mkdirSync(`${version}/server/windows`, { recursive: true });
  copyFileSync(`${source}/${PROGRAM}`, `${root}/${PROGRAM}`);
  writeFileSync(`${root}/install.json`, JSON.stringify({ current }));
  for (const part of readdirSync(from)) {
    if (part !== 'server' && part !== 'v8') symlinkSync(realpathSync(`${from}/${part}`), `${version}/${part}`, 'junction');
  }
  const server = realpathSync(`${from}/server`);
  const real = (name) => JSON.stringify(pathToFileURL(`${server}/${name}`).href);
  symlinkSync(`${server}/node_modules`, `${version}/server/node_modules`, 'junction');
  copyFileSync(`${server}/bootstrap.sql`, `${version}/server/bootstrap.sql`);
  writeFileSync(`${version}/server/windows/preload.mjs`, `import ${real('windows/preload.mjs')};\n`);
  writeFileSync(`${version}/server/windows/launch.mjs`, launcher(real, readFileSync(`${server}/windows/launch.mjs`, 'utf8')));
}

export class Bench {
  constructor(root, data, name) {
    this.root = resolve(root);
    this.data = resolve(data);
    this.instance = instanceOf(data, name);
    // An interrupted test leaves nothing behind: the death of the host takes all its processes with it.
    process.on('exit', () => this.host?.kill('SIGKILL'));
  }

  static async create(root, data, settings = {}) {
    if (existsSync(data)) throw new Error(`${data} already exists: choose a new folder`);
    mkdirSync(`${data}/config`, { recursive: true });
    const [web, postgres, valkey, ml] = await Promise.all([freePort(), freePort(), freePort(), freePort()]);
    // The tests read messages: they want them in French, whatever the language of Windows. They do not
    // look for a new version on the Internet.
    const all = { language: 'fr', web: { port: web }, ports: { postgres, valkey, ml }, startup: { startServer: false }, update: { check: false }, ...settings };
    writeFileSync(`${data}/config/settings.json`, JSON.stringify(all));
    const bench = new Bench(root, data);
    bench.port = web;
    return bench;
  }

  /** Starts the host, without an icon by default. */
  async launch(mode = ['serve']) {
    this.host = spawn(`${this.root}/${PROGRAM}`, [...mode, '--data', this.data], { stdio: 'ignore', windowsHide: true });
    this.exited = new Promise((done) => this.host.once('exit', (code) => done(code)));
    if (!(await until(() => this.ask({ cmd: 'status' }).catch(() => undefined), 10, 50))) throw new Error('host unreachable');
  }

  ask(request) {
    return new Promise((done, fail) => {
      const socket = connect(`\\\\.\\pipe\\${this.instance}`);
      let text = '';
      socket.setEncoding('utf8');
      socket.on('error', fail);
      socket.on('connect', () => socket.write(`${JSON.stringify(request)}\n`));
      socket.on('data', (chunk) => {
        text += chunk;
        if (!text.endsWith('\n')) return;
        socket.destroy();
        const answer = JSON.parse(text);
        if (answer.ok) done(answer.data);
        else fail(new Error(answer.error));
      });
    });
  }

  status() {
    return this.ask({ cmd: 'status' });
  }

  async phase(expected, seconds) {
    let status;
    const reached = await until(async () => {
      status = await this.status();
      return status.phase === expected || (status.phase === 'failed' && expected !== 'failed');
    }, seconds, 100);
    if (!reached || status.phase !== expected) throw new Error(`"${expected}" expected, got "${status.phase}": ${status.message}`);
    return status;
  }

  async start(seconds = 120) {
    await this.ask({ cmd: 'start' });
    await this.phase('running', seconds);
    return until(async () => (await this.status()).components.some((item) => item.name === 'microservices' && item.running), 60);
  }

  async stop(seconds = 90) {
    await this.ask({ cmd: 'stop' });
    return this.phase('stopped', seconds);
  }

  async quit() {
    await this.ask({ cmd: 'quit' }).catch(() => {});
    return this.exited;
  }

  save(settings) {
    return this.ask({ cmd: 'save', settings });
  }

  async backups() {
    return (await this.ask({ cmd: 'backups' })).items;
  }

  /** Makes a backup on demand and returns its description. */
  async backUp() {
    const start = performance.now();
    const before = (await this.backups()).length;
    await this.ask({ cmd: 'backup' });
    await until(async () => (await this.backups()).length > before || (await this.status()).backup.error, 120, 100);
    await until(async () => !(await this.status()).backup.running, 10, 50);
    return { ...(await this.backups())[0], seconds: since(start) };
  }

  /** Waits for the jobs to be over: nothing left to do, three times in a row. */
  async idle(seconds = 240) {
    let quiet = 0;
    return until(async () => {
      const { active, waiting } = (await this.status()).queues;
      quiet = active === 0 && waiting === 0 ? quiet + 1 : 0;
      return quiet === 3;
    }, seconds, 700);
  }

  /** Follows the steps shown to the user until they change and `phase` is reached. Returns each list seen, in order. */
  async steps(phase, seconds = 120) {
    const seen = [];
    await until(async () => {
      const status = await this.status();
      const text = status.steps.map(({ name, state }) => `${name}=${state}`).join(' ');
      if (seen.at(-1)?.text !== text) seen.push({ text, steps: status.steps });
      return seen.length > 1 && status.phase === phase;
    }, seconds, 20);
    return seen;
  }

  /** Gives a long command and waits for its report, with the server running again. */
  async outcome(order, seconds = 180) {
    const before = JSON.stringify((await this.status()).notice);
    const start = performance.now();
    await this.ask(order);
    const reached = await until(async () => {
      const { notice, phase } = await this.status();
      return notice && JSON.stringify(notice) !== before && phase === 'running';
    }, seconds, 100);
    if (!reached) throw new Error(`no report after ${seconds} s: ${JSON.stringify(await this.status())}`);
    return { ...(await this.status()).notice, seconds: since(start) };
  }

  async albums() {
    return (await this.api('GET', '/albums')).map((album) => album.albumName).sort().join(', ');
  }

  album(albumName) {
    return this.api('POST', '/albums', { albumName });
  }

  log(name) {
    const path = `${this.data}/logs/${name}.log`;
    return existsSync(path) ? readFileSync(path, 'utf8') : '';
  }

  /**
   * A process and its descendants according to Windows, and not to the host: `id`, `parent`, `name`, `command`, `cpu` in
   * seconds, `memory` and `peak` in MiB.
   */
  family(pid) {
    const { current } = JSON.parse(readFileSync(`${this.root}/install.json`, 'utf8'));
    const python = `${this.root}/versions/${current}/ml/python/python.exe`;
    const script = fileURLToPath(new URL('processes.py', import.meta.url));
    return JSON.parse(execFileSync(python, ['-I', '-S', '-B', script, String(pid)], { encoding: 'utf8', maxBuffer: 1 << 26 }));
  }

  /** Everything the host started and that is still alive. */
  tree() {
    return this.family(this.host.pid).slice(1);
  }

  /** Processes the host itself holds: the same list before and after proves that nothing was restarted. */
  services() {
    return this.tree().filter(({ parent }) => parent === this.host.pid).map(({ id, name }) => `${name} ${id}`).sort().join(', ');
  }

  async api(method, path, body, type) {
    const headers = {};
    if (this.token) headers.authorization = `Bearer ${this.token}`;
    if (body && !(body instanceof FormData)) headers['content-type'] = type ?? 'application/json';
    const response = await fetch(`http://127.0.0.1:${this.port}/api${path}`, {
      method,
      headers,
      body: body && !(body instanceof FormData) ? JSON.stringify(body) : body,
      signal: AbortSignal.timeout(30_000),
    });
    const text = await response.text();
    if (!response.ok) throw new Error(`${method} ${path} : ${response.status} ${text.slice(0, 200)}`);
    return text ? JSON.parse(text) : undefined;
  }

  async admin() {
    this.account = { email: 'test@iwe.localhost', password: crypto.randomUUID(), name: 'Test' };
    await this.api('POST', '/auth/admin-sign-up', this.account);
    ({ accessToken: this.token } = await this.api('POST', '/auth/login', this.account));
  }

  async upload(file, name = basename(file)) {
    const form = new FormData();
    // Read as it is sent: a bench that loads a whole video would distort the memory measurement.
    form.set('assetData', await openAsBlob(file), name);
    form.set('fileCreatedAt', '2024-06-01T10:00:00.000Z');
    form.set('fileModifiedAt', '2024-06-01T10:00:00.000Z');
    return (await this.api('POST', '/assets', form)).id;
  }

  async thumbnail(id) {
    const response = await fetch(`http://127.0.0.1:${this.port}/api/assets/${id}/thumbnail?size=preview`, {
      headers: { authorization: `Bearer ${this.token}` },
    });
    return response.ok ? Buffer.from(await response.arrayBuffer()) : undefined;
  }

  component(status, name) {
    return status.components.find((item) => item.name === name);
  }
}