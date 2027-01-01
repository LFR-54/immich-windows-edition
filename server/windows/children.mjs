import { spawn as nativeSpawn } from 'node:child_process';
import { availableParallelism, setPriority, constants } from 'node:os';
import { basename } from 'node:path';
import { emit } from './events.mjs';
export * from 'node:child_process';

const live = new Map();
let paused = false, deadline, timer, abandon;

function sync(child, state) {
  // SIGSTOP from HLS backpressure and the host's queue pause are independent.
  const suspended = state.signal || (paused && !state.hls);
  if (state.suspended === suspended || !live.has(child)) return;
  state.suspended = suspended;
  emit(suspended ? 'suspend' : 'resume', { pid: child.pid });
}

export function pauseConversions(value) {
  paused = value;
  for (const [child, state] of live) sync(child, state);
}

function armDeadline() {
  if (!abandon || timer || ![...live.values()].some(state => !state.hls)) return;
  timer = setTimeout(() => {
    timer = undefined;
    let interrupted = false;
    for (const [child, state] of live) {
      if (!state.hls) {
        interrupted = true;
        child.kill('SIGKILL');
      }
    }
    // Exit in this turn, before the child exit handler can fail the active BullMQ job.
    if (interrupted) abandon();
  }, Math.max(0, deadline - performance.now())).unref();
}

export function drainConversions(onTimeout) {
  deadline = performance.now() + 3000;
  abandon = onTimeout;
  armDeadline();
}

export function spawn(command, ...args) {
  const ffmpeg = /^ffmpeg(?:\.exe)?$/i.test(basename(command));
  const hls = ffmpeg && Array.isArray(args[0]) && args[0].includes('-hls_flags');
  const option = (flag, value) => args[0].some((arg, i) => arg === flag && args[0][i + 1] === value);
  const preview = ffmpeg && Array.isArray(args[0]) && option('-frames:v', '1')
    && option('-c:v', 'png') && option('-f', 'image2pipe');
  if (hls || preview) {
    // The encoder has its own -threads option. One decoder thread can fall
    // behind on 4K HEVC and all-intra H.264. Cap at four to bound the number
    // of large decoded frames kept in memory during real-time playback.
    // Only one frame is used for previews. A single 16-bit ProRes PNG can
    // exceed 100 MiB, so avoid parallel input AND output frame queues.
    const threads = preview ? 1 : Math.max(1, Math.min(4, Math.floor(availableParallelism() / 2)));
    const input = args[0].indexOf('-i');
    if (input >= 0) {
      const flags = args[0].slice(0, input);
      if (!flags.some(flag => /^-threads(?::v)?$/.test(flag))) flags.push('-threads:v', String(threads));
      const rest = args[0].slice(input);
      if (preview && !rest.some(flag => /^-threads(?::v)?$/.test(flag))) rest.splice(-1, 0, '-threads:v', '1');
      args[0] = ['-filter_threads', '1', ...flags, ...rest];
    }
  }
  const child = nativeSpawn(ffmpeg ? process.env.FFMPEG_PATH : command, ...args);
  if (ffmpeg && child.pid) {
    if (hls) {
      try { setPriority(child.pid, constants.priority.PRIORITY_NORMAL); }
      catch (error) { console.warn('HLS priority', error.code); }
    }
    const state = { hls, signal: false, suspended: false };
    const kill = child.kill.bind(child);
    live.set(child, state);
    child.once('exit', () => live.delete(child));
    child.kill = signal => {
      if (signal !== 'SIGSTOP' && signal !== 'SIGCONT') return kill(signal);
      if (!live.has(child) || child.exitCode !== null || child.signalCode !== null) return false;
      state.signal = signal === 'SIGSTOP';
      sync(child, state);
      return true;
    };
    sync(child, state);
    armDeadline();
  }
  return child;
}
