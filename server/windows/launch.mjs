import { createInterface } from 'node:readline';
import { isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import postgres from 'postgres';
import { drainConversions, pauseConversions } from './children.mjs';
import { emit } from './events.mjs';
import { protectListeners } from './near.mjs';

const role = process.argv[2];
const env = process.env;
if (!['api', 'microservices'].includes(role) || env.VITRINE_EMBEDDED !== '1') {
  throw new Error('Use node --import ./windows/preload.mjs ./windows/launch.mjs api|microservices');
}
if (role === 'api') protectListeners(env.VITRINE_NEAR);
for (const name of ['DB_USERNAME', 'DB_DATABASE_NAME', 'DB_PASSWORD', 'REDIS_PASSWORD']) {
  if (!env[name]) throw new Error('Missing ' + name);
}
for (const name of ['IMMICH_MEDIA_LOCATION', 'PG_BIN', 'FFMPEG_PATH', 'FFPROBE_PATH']) {
  if (!isAbsolute(env[name] ?? '') || !/^[a-z]:[\\/]/i.test(env[name])) throw new Error('Invalid ' + name);
}
const drives = env.VITRINE_LOCAL_DRIVES;
if (drives !== undefined && (!/^[A-Z]{1,26}$/.test(drives) || new Set(drives).size !== drives.length)) {
  throw new Error('Invalid VITRINE_LOCAL_DRIVES');
}
if (env.IMMICH_CONFIG_FILE && !/^[a-z]:[\\/]/i.test(env.IMMICH_CONFIG_FILE)) throw new Error('Invalid IMMICH_CONFIG_FILE');
for (const name of ['IMMICH_PORT', 'DB_PORT', 'REDIS_PORT']) {
  if (!/^\d+$/.test(env[name]) || +env[name] < 1 || +env[name] > 65535) throw new Error('Invalid ' + name);
}
if (env.DB_URL || env.REDIS_URL || env.REDIS_SOCKET) throw new Error('Use discrete loopback connection parameters');
if (env.IMMICH_MACHINE_LEARNING_URL) {
  const url = new URL(env.IMMICH_MACHINE_LEARNING_URL);
  if (url.protocol !== 'http:' || url.hostname !== '127.0.0.1' || !url.port || url.username || url.password) {
    throw new Error('Invalid local ML relay');
  }
  env.IMMICH_CONFIG_MACHINE_LEARNING_URLS = JSON.stringify([url.origin]);
  delete env.IMMICH_MACHINE_LEARNING_URL;
} else if (env.VITRINE_ML === '1') {
  throw new Error('Missing local ML relay');
}
env.NODE_ENV = env.IMMICH_ENV = 'production';
env.DB_HOSTNAME = env.REDIS_HOSTNAME = '127.0.0.1';
env.DB_VECTOR_EXTENSION = 'pgvector';
env.IMMICH_WORKERS_INCLUDE = role;
env.IMMICH_BUILD_DATA ??= fileURLToPath(new URL('../../build/', import.meta.url)).replaceAll('\\', '/');
env.IMMICH_HOST = role === 'api' ? env.IMMICH_HOST || '127.0.0.1' : '127.0.0.1';
env.IMMICH_TRUSTED_PROXIES ??= '127.0.0.1';
env.PGIDLE_TIMEOUT ??= '10';
env.NO_COLOR = '1';
const input = createInterface({input: process.stdin, crlfDelay: Infinity});
let app, jobs, closePools, exitCode, closing, ready = false, paused = [], wanted = false;
let commands = Promise.resolve();
let migrating = false, inMaintenance = false, earlyDeadline;
let recovery;
function requeue() {
  if (!ready || !jobs) return emit('requeued', { error: 'not-ready' });
  if (recovery) return emit('requeued', { error: 'busy' });
  // An enumeration can take minutes. Keep accepting pause/resume during it.
  recovery = import('./requeue.mjs').then(({ requeueMissing }) => requeueMissing(app, jobs))
    .then(result => emit('requeued', result), error => {
      console.error('Windows Edition recovery', error?.name, error?.code);
      emit('requeued', { error: 'queue-failed' });
    }).finally(() => { recovery = undefined; });
}
let counting, lastCounts;
async function status(periodic = false) {
  if (closing || (periodic && counting)) return;
  let counts;
  if (jobs) {
    try {
      counting ??= jobs.vitrineCounts().finally(() => { counting = undefined; });
      counts = await counting;
    } catch (error) {
      if (!closing) console.warn('Windows Edition queues', error?.name, error?.code);
    }
  }
  const state = {ready, paused: paused.length > 0, names: paused, ...counts};
  const key = JSON.stringify(state);
  if (!closing && (!periodic || lastCounts !== key)) emit('queues', state);
  lastCounts = key;
}
function stop(code) {
  exitCode ??= code;
  if (!ready) {
    // Nest may own SQL sessions before returning the application. Finish the
    // current batch, then drain normally, without announcing a ready worker.
    if (!migrating) earlyDeadline ??= setTimeout(() => process.exit(exitCode), 15_000).unref();
    return;
  }
  if (closing) return;
  clearTimeout(earlyDeadline);
  closing = true;
  drainConversions(() => process.exit(exitCode));
  input.close();
  void (async () => {
    await Promise.all([commands, recovery]);
    await jobs?.drainWorkers();
    await app.close();
    await (await import('./images.mjs')).exiftool.end();
    await (await import('../app/dist/utils/vitrine-remote.js')).clearRemoteCopies();
    await closePools();
    process.exit(exitCode);
  })().catch(fail);
}
function fail(error) {
  console.error('Windows Edition', error?.name, error?.code, error?.message);
  process.exit(1);
}
input.on('close', () => stop(0));
input.on('line', line => {
  let command;
  try { command = JSON.parse(line); } catch { return; }
  const op = command?.op;
  if (op === 'password' && role === 'api') {
    if (!ready || inMaintenance || closing || exitCode !== undefined) return emit('password', { error: 'not-ready' });
    commands = commands.then(async () => {
      const { resetPassword } = await import('./password.mjs');
      await resetPassword(app, command);
    }).catch(() => emit('password', { error: 'failed' }));
    return;
  }
  if (op === 'requeue-missing' && role === 'microservices' && !closing) return requeue();
  if (op === 'stop') return stop(0);
  if (op === 'status') return status();
  if (role !== 'microservices' || (op !== 'pause' && op !== 'resume') || closing) return;
  const pause = wanted = op === 'pause';
  pauseConversions(pause);
  if (!ready) return;
  commands = commands.then(async () => {
    paused = await jobs.setLocalPause(pause);
    status();
  }).catch(fail);
});

// Preserve main.ts's maintenance lock and startup check without starting a second supervisor.
async function maintenance() {
  const db = postgres({host: env.DB_HOSTNAME, port: +env.DB_PORT, username: env.DB_USERNAME,
    database: env.DB_DATABASE_NAME, password: env.DB_PASSWORD, max: 1, connect_timeout: 5});
  try {
    const [account] = await db`select rolsuper, rolcreatedb, rolcreaterole, datdba = r.oid as owner
      from pg_roles r join pg_database d on d.datname = current_database() where rolname = current_user`;
    if (!account?.owner || account.rolsuper || account.rolcreatedb || account.rolcreaterole) {
      throw new Error('Expected the dedicated unprivileged database owner');
    }
    const { DatabaseLock, SystemMetadataKey } = await import('../app/dist/enum.js');
    for (;;) {
      if (exitCode !== undefined) return false;
      const [row] = await db`select pg_try_advisory_lock(${DatabaseLock.MaintenanceOperation}) as free`;
      if (row.free) break;
      await sleep(500);
    }
    const [table] = await db`select to_regclass('public.system_metadata') is not null as present`;
    if (!table.present) return false;
    const [state] = await db`select value from public.system_metadata where key = ${SystemMetadataKey.MaintenanceMode}`;
    return state?.value?.isMaintenanceMode === true;
  } finally {
    await db.end();
  }
}

async function start() {
  const active = await maintenance();
  if (exitCode !== undefined) process.exit(exitCode);
  if (active && role === 'microservices') process.exit(75);
  if (role === 'microservices') {
    await (await import('../app/dist/utils/vitrine-remote.js')).recoverRemoteScratch();
  }
  const worker = active ? 'maintenance' : role;
  const { AppRepository } = await import('../app/dist/repositories/app.repository.js');
  AppRepository.requestRestart = () => stop(7);
  ({ closePools } = await import('../app/dist/utils/database.js'));
  const { bootstrap } = await import('../app/dist/workers/' + worker + '.js');
  const { DatabaseRepository } = await import('../app/dist/repositories/database.repository.js');
  DatabaseRepository.onMigration = active => {
    migrating = active;
    emit('migration', { active });
    if (active) {
      clearTimeout(earlyDeadline);
      earlyDeadline = undefined;
    } else if (!ready && exitCode !== undefined) stop(exitCode);
  };
  if (worker === 'microservices') {
    const { MapRepository } = await import('../app/dist/repositories/map.repository.js');
    MapRepository.stopping = () => exitCode !== undefined;
    const { TranscodingService } = await import('../app/dist/services/transcoding.service.js');
    TranscodingService.onPlayback = sessions => emit('playback', { active: sessions > 0, sessions });
  }
  // Loading the worker blocks the event loop. The first turn can end the current
  // iteration. The second follows a poll for stop requests received during import.
  for (let turn = 0; turn < 2; turn++) await new Promise(setImmediate);
  if (exitCode !== undefined) process.exit(exitCode);
  // Nothing is open before this event: the host may end the process without waiting.
  emit('opening');
  app = await bootstrap();
  inMaintenance = active;
  if (active) {
    const { MaintenanceWorkerService } = await import('../app/dist/maintenance/maintenance-worker.service.js');
    const service = app.get(MaintenanceWorkerService);
    const publish = async () => emit('maintenance', { active: true, url: await service.getLocalLoginUrl() });
    await publish();
    // Refresh before the four-hour token expires, including after a long maintenance.
    setInterval(() => publish().catch(fail), 3 * 3600_000).unref();
  }
  if (role === 'microservices') {
    const { JobRepository } = await import('../app/dist/repositories/job.repository.js');
    jobs = app.get(JobRepository);
    if (wanted) paused = await jobs.setLocalPause(true);
  }
  ready = true;
  if (exitCode !== undefined) return stop(exitCode);
  emit('ready', {maintenance: active, port: app.getHttpServer().address().port});
  if (jobs) {
    void status();
    setInterval(() => void status(true), 5000).unref();
  }
}
start().catch(fail);
