// Real TCP, HTTP and WebSocket upgrade probes. No external address is ever bound.
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { connect, BlockList } from 'node:net';
import { channel } from 'node:diagnostics_channel';
import { protectListeners } from '../windows/near.mjs';

const loopback = '127.0.0.1';
const other = '127.0.0.2';
const permitted = '10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10';
function visit(port, localAddress, upgrade) {
  return new Promise((resolve, reject) => {
    const client = connect({ port, host: loopback, localAddress });
    let text = '', connected = false;
    client.setTimeout(5000, () => client.destroy(Error('timeout')));
    client.on('connect', () => {
      connected = true;
      const headers = upgrade ? 'Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13' : 'Connection: close';
      client.write('GET / HTTP/1.1\r\nHost: localhost\r\n' + headers + '\r\n\r\n');
    });
    client.on('data', chunk => { text += chunk; });
    client.on('error', error => {
      if (!connected || !['ECONNRESET', 'EPIPE'].includes(error.code)) reject(error);
    });
    client.on('close', () => resolve(text));
  });
}
async function probe({ blockList, allowed, alias, testRanges = false }) {
  const count = { connections: 0, requests: 0, upgrades: 0, sockets: 0 };
  const server = createServer((_, res) => {
    count.requests++;
    res.end('OK');
  });
  if (blockList) server.blockList = blockList;
  server.on('connection', () => count.connections++);
  server.on('upgrade', (_req, socket) => {
    count.upgrades++;
    socket.end('HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n');
  });
  const observe = ({ socket }) => { if (socket.server === server) count.sockets++; };
  const diagnostic = channel('net.server.socket');
  diagnostic.subscribe(observe);
  try {
    server.listen(0, loopback);
    await once(server, 'listening');
    const { port } = server.address();
    if (testRanges) {
      for (const address of ['10.0.0.1', '172.31.0.1', '192.168.254.1', '100.127.255.254']) assert(!server.blockList.check(address));
      for (const address of ['100.128.0.1', '172.32.0.1', '192.169.0.1', '127.0.0.2', '203.0.113.1']) assert(server.blockList.check(address));
      assert(server.blockList.check('::1', 'ipv6'));
    }
    for (const [source, ok] of [[loopback, allowed], [other, alias]]) {
      for (const upgrade of [false, true]) {
        const response = await visit(port, source, upgrade);
        if (!ok) assert.equal(response, '');
        else assert(response.startsWith(upgrade ? 'HTTP/1.1 101' : 'HTTP/1.1 200'));
      }
    }
    const accepted = Number(allowed) + Number(alias);
    assert.deepEqual(count, { connections: accepted * 2, requests: accepted, upgrades: accepted, sockets: accepted * 2 });
    console.log(JSON.stringify({ allowed, alias, ...count }));
  } finally {
    diagnostic.unsubscribe(observe);
    server.close();
  }
}
protectListeners(undefined);
await probe({ allowed: true, alias: true });
for (const value of ['', ' ', '0.0.0.0/0', '10.0.0.0/7', '127.0.0.0/8', permitted + ',', permitted + ',10.0.0.0/8']) {
  assert.throws(() => protectListeners(value), /Invalid VITRINE_NEAR/);
}
protectListeners(permitted);
await probe({ allowed: true, alias: false, testRanges: true });
const rejectLocal = new BlockList();
rejectLocal.addAddress(loopback);
await probe({ blockList: rejectLocal, allowed: false, alias: false });
console.log('TCP admission OK');
