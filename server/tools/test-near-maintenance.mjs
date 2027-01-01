// Real Immich API, maintenance and Engine.IO behind the Vitrine launcher.
// Only run on a new disposable data folder. The database is left in maintenance.
import assert from 'node:assert/strict';
import { connect } from 'node:net';
import { Vitrine, until } from '../../tests/host/bench.mjs';

const [root, data] = process.argv.slice(2);
const h = await Vitrine.create(root, data, { limits: { cpuPercent: 25, playbackPercent: 25 } });
function response(localAddress, ws) {
  return new Promise((resolve, reject) => {
    const client = connect({ port: h.port, host: '127.0.0.1', localAddress });
    let text = '', connected = false;
    client.setTimeout(8000, () => client.destroy(Error('timeout')));
    client.on('connect', () => {
      connected = true;
      const path = ws ? '/api/socket.io/?EIO=4&transport=websocket' : '/api/admin/maintenance/status';
      const headers = ws ? 'Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13' : 'Connection: close';
      client.write('GET ' + path + ' HTTP/1.1\r\nHost: 127.0.0.1:' + h.port + '\r\n' + headers + '\r\n\r\n');
    });
    client.on('data', chunk => {
      text += chunk;
      if (text.includes('\r\n\r\n')) client.destroy();
    });
    client.on('error', error => {
      if (!connected || !['ECONNRESET', 'EPIPE'].includes(error.code)) reject(error);
    });
    client.on('close', () => resolve(text.split('\r\n')[0]));
  });
}
async function probe(phase) {
  for (const ws of [false, true]) {
    const local = await response('127.0.0.1', ws);
    const rejected = await response('127.0.0.2', ws);
    console.log(phase, ws ? 'WS' : 'HTTP', local.slice(0, 12), 'outsider', rejected.length);
    assert(local.startsWith(ws ? 'HTTP/1.1 101' : 'HTTP/1.1 200'));
    assert.equal(rejected, '');
  }
}
try {
  await h.launch();
  assert(await h.start(180));
  assert(await until(async () => (await h.status()).queues?.ready === true, 180));
  await h.admin();
  await probe('api');
  await h.api('POST', '/admin/maintenance', { action: 'start' });
  assert(await until(async () => (await h.status()).phase === 'maintenance', 180));
  await probe('maintenance');
} finally {
  if (h.host) await h.quit();
}
